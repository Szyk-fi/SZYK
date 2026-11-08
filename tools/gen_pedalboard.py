#!/usr/bin/env python3
"""Generates assets/presets/pedalboard.json: whole pedal chains (up to 10 slots, signal order = list order).

Regenerate: python3 tools/gen_pedalboard.py
Control names and switch labels are checked against tools/pedal_catalogue.txt (a dump of the app's own pedal table:
CAT_DUMP=<file> cargo test --release --bin portamax-sim pedal_catalogue -- --ignored).
A knob takes 0..1; a switch takes its label ("ASYM") or its index. P(id, {"E.LEVEL": .3}, DRIVE=.5, off=True).
Keys are matched ignoring case, spaces and hyphens (PRE_DELAY = PRE-DELAY); OCT_M1 = "OCT -1", OCT_P1 = "OCT +1".
"""
import json, re, os

HERE = os.path.dirname(os.path.abspath(__file__))


def canon(s):
    s = re.sub(r"(?<=[A-Z])-(?=[A-Z])", "", s.upper())
    s = s.replace(" -", "M").replace(" +", "P")
    return re.sub(r"[^A-Z0-9]", "", s)


SYNC = ["FREE", "1/4", "DOT 1/8", "1/8"]
CAT = {}
cur = None
for ln in open(os.path.join(HERE, "pedal_catalogue.txt")):
    ln = ln.rstrip("\n")
    if not ln.strip():
        continue
    if not ln.startswith("   "):
        cur = ln.split()[0]
        CAT[cur] = {}
    else:
        m = re.match(r"\s+(.+?)\*? = ([\d.]+) (knob|sw) (.*)$", ln)
        name, kind, rest = m.group(1), m.group(3), m.group(4)
        labels = None
        if kind == "sw":
            labels = rest.split("/")
            if name.startswith("SYNC"):
                labels = SYNC
            if name == "TAP DIV" and cur == "pulse_trem":
                labels = ["1/4", "1/8", "1/8T", "1/16"]
        CAT[cur][canon(name)] = (name, labels)

PRESETS = []
NAMES = set()


def P(pid, extra=None, off=False, **kw):
    d = dict(extra or {})
    d.update(kw)
    assert pid in CAT, pid
    out = {}
    for k, v in d.items():
        ck = canon(k)
        assert ck in CAT[pid], f"{pid}: no control {k}"
        name, labels = CAT[pid][ck]
        if labels is not None:
            if isinstance(v, str):
                assert v in labels, f"{pid}.{k}: {v} not in {labels}"
                v = labels.index(v)
            assert isinstance(v, int) and 0 <= v < len(labels), f"{pid}.{k} {v}"
        else:
            assert isinstance(v, (int, float)) and not isinstance(v, bool) and 0 <= v <= 1, f"{pid}.{k}={v}"
        out[name] = v
    return {"pedal": pid, "on": not off, "set": out}


def c(cat, name, char, purpose, bpm, *links, **opt):
    assert len(name) <= 24 and name not in NAMES, name
    assert 1 <= len(links) <= 10, name
    assert len(purpose) >= 12
    NAMES.add(name)
    e = {"name": name, "category": cat, "character": char, "purpose": purpose, "bpm": bpm, "chain": list(links)}
    e.update(opt)
    assert all(k in ("output", "width", "out_mode") for k in opt)
    PRESETS.append(e)


# ------------------------------------------------------------------------------------------------ Clean Tone
K = "Clean Tone"
c(K, "Glass Leveler", "bright", "An even, glossy clean for chord work: gentle opto levelling and a touch of chorus.", 100,
  P("opto_level", PEAK_REDUCTION=.4, GAIN=.55), P("chorale", RATE=.25, DEPTH=.3, OUTPUT="CHORUS"))
c(K, "Bell Spring", "bright", "Squashed, ringing clean with a short spring: the classic surf-adjacent rhythm sound.", 120,
  P("squeeze_comp", OUTPUT=.3, SENSITIVITY=.45, ATTACK="FAST"), P("spring_tank", DWELL=.6, MIX=.4, DECAY=.45, TANK="MEDIUM"))
c(K, "Studio Sparkle", "bright", "Lifts a DI guitar with treble-lifted compression and a small room.", 96,
  P("squeeze_comp", OUTPUT=.4, SENSITIVITY=.3, TREBLE_LIFT="ON", ATTACK="FAST"), P("plate_hall", DECAY=.25, MIX=.15, ROOM="ROOM"), output=.6)
c(K, "Warm Opto Ballad", "warm", "A soft, tube-coloured opto clean with slow vibrato for ballads.", 72,
  P("opto_level", PEAK_REDUCTION=.55, GAIN=.5, MODE="COMPRESS", TUBE_COLOUR="ON"), P("swirl_vibe", SPEED=.3, INTENSITY=.4, MODE="VIBRATO"), P("plate_hall", DECAY=.4, MIX=.2, ROOM="HALL"))
c(K, "Dry Pocket", "tight", "Tight, dry compression for funk and fingerstyle where the notes should not bloom.", 108,
  P("squeeze_comp", OUTPUT=.25, SENSITIVITY=.7, ATTACK="FAST", BLEND=.8), P("gilded_boost", GAIN=.2, TREBLE=.55))
c(K, "Chorus Shimmer", "wide", "Two-tap chorus on a clean tone for open, wide arpeggios.", 90,
  P("chorale", RATE=.35, DEPTH=.5, DUAL_TAP="ON", TONE=.6), P("clean_delay", {"E.LEVEL": .2, "F.BACK": .25, "TIME": .35}, RANGE=1))
c(K, "Slap Room", "roomy", "A single slapback and a small room: a clean tone that still sounds like it is in a space.", 110,
  P("clean_delay", {"E.LEVEL": .45, "F.BACK": .1, "TIME": .22}, RANGE=1, TONE=.6), P("plate_hall", DECAY=.2, SIZE=.3, MIX=.18, ROOM="ROOM"))
c(K, "Ice Pick Boost", "bright", "A high-gain clean boost that sharpens single-note lines without distorting.", 100,
  P("gilded_boost", GAIN=.5, TREBLE=.75, BASS=.3), P("opto_level", PEAK_REDUCTION=.25, GAIN=.5, MODE="LIMIT"), output=0.66)
c(K, "Fat Neck Pickup", "dark", "Rolls the top off and compresses: a jazzy neck-pickup tone from any guitar.", 84,
  P("gilded_boost", GAIN=.3, TREBLE=.15, BASS=.7), P("opto_level", PEAK_REDUCTION=.5, GAIN=.55, HF_EMPHASIS=0), P("spring_tank", MIX=.18, TONE=.3, DECAY=.3, TANK="SHORT"))
c(K, "Vibe Clean", "moving", "A clean tone with a pulsing chorus-vibe for slow rhythm parts.", 80,
  P("swirl_vibe", SPEED=.35, INTENSITY=.6, MODE="CHORUS", BULB_LAG=.7), P("spring_tank", DWELL=.4, MIX=.25, DECAY=.4))
c(K, "Amp-In-A-Box Clean", "round", "Gentle edge-of-breakup drive and spring: a plugged-straight-in amp feel.", 100,
  P("amber_drive", DRIVE=.2, TONE=.5, LEVEL=.55, VOICING="CLASSIC"), P("spring_tank", MIX=.3, DECAY=.4))
c(K, "Rotary Clean", "swirling", "Slow rotary speaker on a clean tone for organ-ish chord pads.", 66,
  P("opto_level", PEAK_REDUCTION=.35, GAIN=.5), P("whirl_rotary", SPEED="SLOW", ACCEL=.5, DRIVE=.2, BALANCE=.5, DISTANCE=.5, MIX=.9))

# ------------------------------------------------------------------------------------------------ Crunch
K = "Crunch"
c(K, "Blues Break-Up", "warm", "Boost into a mild drive plus tape slap: the staple blues-rock crunch.", 96,
  P("gilded_boost", GAIN=.3), P("amber_drive", DRIVE=.45, TONE=.55), P("tape_echo", TIME=.3, REPEATS=.2, ECHO=.25))
c(K, "Brit Stack", "mid-forward", "Mid-hump asymmetric drive for classic-rock riffs.", 112,
  P("amber_drive", DRIVE=.62, TONE=.55, LEVEL=.5, VOICING="ASYM", MID_HUMP=.6), P("plate_hall", DECAY=.25, MIX=.12, ROOM="ROOM"))
c(K, "Tight Screamer", "mid-forward", "Low-gain drive with bass cut, to tighten a loud amp.", 120,
  P("amber_drive", DRIVE=.3, TONE=.6, LEVEL=.65, VOICING="CLASSIC", BASS_CUT="ON", MID_HUMP=.5), output=0.67)
c(K, "Rodent Rhythm", "tight", "A filtered op-amp distortion for palm-muted rhythm guitar.", 128,
  P("rodent_dist", DISTORTION=.55, FILTER=.4, VOLUME=.5, CLIPPING="SILICON"), P("squeeze_comp", SENSITIVITY=.4, ATTACK="FAST"))
c(K, "LED Roar", "open", "LED clipping for a more open, dynamic distortion that cleans up with the volume knob.", 104,
  P("rodent_dist", DISTORTION=.6, FILTER=.3, VOLUME=.5, CLIPPING="LED", OP_AMP="OP07"), P("spring_tank", MIX=.2))
c(K, "Orange Boost Stage", "thick", "Two gain stages with diode clipping: a thick rock lead-rhythm in one box.", 116,
  P("orange_dist", DIST=.55, TONE=.5, LEVEL=.5, CLIPPING="LED", BOOST_STAGE="ON"), P("clean_delay", {"E.LEVEL": .2, "F.BACK": .2, "TIME": .4}), output=0.65)
c(K, "Slim Dirt Plate", "dry", "A mild 1N4148 dirt pedal with no effects: the bare, dry crunch for a recording.", 100,
  P("orange_dist", DIST=.35, TONE=.45, LEVEL=.55, CLIPPING="1N4148", BOOST_STAGE="OFF"))
c(K, "Chime And Grit", "bright", "Slight overdrive under a chorus: edge-of-breakup shimmer with some bite.", 124,
  P("amber_drive", DRIVE=.3, TONE=.7, LEVEL=.5, BRIGHT="ON"), P("clean_delay", {"E.LEVEL": .4, "F.BACK": .35, "TIME": .5}, RANGE=1, TONE=.55), P("chorale", RATE=.3, DEPTH=.25))
c(K, "Garage Wobble", "gritty", "Dirt with a rough tremolo for garage-rock rhythm.", 132,
  P("rodent_dist", DISTORTION=.5, FILTER=.5, VOLUME=.5), P("pulse_trem", RATE=.55, DEPTH=.55, TYPE="BIAS", WAVE="SQUARE"))
c(K, "Slow Burn Country", "twangy", "Compressed, slightly dirty tone with spring for twangy country picking.", 108,
  P("squeeze_comp", SENSITIVITY=.65, OUTPUT=.25, ATTACK="SLOW"), P("amber_drive", DRIVE=.28, TONE=.65, LEVEL=.5, VOICING="LED"), P("spring_tank", MIX=.3, DECAY=.35))
c(K, "Wah Crunch", "vocal", "Crunch into a heel-toe wah: a ready-to-solo funk-rock tone.", 118,
  P("amber_drive", DRIVE=.4, TONE=.5), P("cry_wah", POSITION=.55, RESONANCE=.6, VOLUME=.5, VOICE="VINTAGE", SOURCE="PEDAL"), output=0.58)
c(K, "Stacked Boosts", "saturated", "A boost slamming a distortion: far more gain than either pedal alone.", 100,
  P("gilded_boost", GAIN=.7, TREBLE=.5, SI_DIODES="ON"), P("rodent_dist", DISTORTION=.45, FILTER=.4, VOLUME=.45, CLIPPING="SILICON"), P("plate_hall", DECAY=.3, MIX=.15))

# ------------------------------------------------------------------------------------------------ Lead & Fuzz
K = "Lead & Fuzz"
c(K, "Singing Sustain", "smooth", "Fuzz with long sustain, a plate and a delay for a violin-like lead.", 76,
  P("round_fuzz", FUZZ=.65, LEVEL=.45, TRANSISTORS="SILICON"), P("tape_echo", TIME=.4, REPEATS=.35, ECHO=.35), P("plate_hall", DECAY=.45, MIX=.25, ROOM="HALL"))
c(K, "Germanium Purr", "warm", "A germanium fuzz that cleans up as you roll the guitar volume down.", 90,
  P("round_fuzz", FUZZ=.55, LEVEL=.5, TRANSISTORS="GERMANIUM", BIAS=.4, TEMP=.5), output=0.66)
c(K, "Big Wall Sludge", "massive", "Huge, scooped sustain: a wall of fuzz for sludge and shoegaze riffs.", 80,
  P("mud_fuzz", SUSTAIN=.75, TONE=.5, VOLUME=.45, VOICING="VINTAGE", SCOOP=.7))
c(K, "RAMS Sustain", "creamy", "A creamy, rounder fuzz voicing for single-note leads.", 84,
  P("mud_fuzz", SUSTAIN=.65, TONE=.6, VOLUME=.45, VOICING="RAMS", SCOOP=.35), P("clean_delay", {"E.LEVEL": .25, "F.BACK": .3, "TIME": .5}, RANGE=1))
c(K, "Modern Fuzz Gate", "tight", "A modern fuzz with the gate on so chugging riffs stop dead between notes.", 140,
  P("mud_fuzz", SUSTAIN=.7, TONE=.45, VOLUME=.45, VOICING="MODERN", GATE="ON"))
c(K, "Wall Of Mids", "thick", "Fuzz with mid push: it sits on top of a dense band mix.", 96,
  P("wall_fuzz", SUSTAIN=.7, TONE=.45, VOLUME=.45, MIDS=.75, GATE_ON="OFF"))
c(K, "Gated Spit", "choppy", "A hard-gated fuzz that sputters out each note: stoner and punk stabs.", 150,
  P("wall_fuzz", SUSTAIN=.8, TONE=.4, VOLUME=.45, MIDS=.4, GATE=.5, GATE_ON="ON"))
c(K, "Starved Fuzz", "glitchy", "A fuzz on a dying battery: it sputters and gates for glitchy lead lines.", 110,
  P("void_fuzz", VOLUME=.7, FUZZ=.8, TONE=.55, CHARACTER="FUZZ", STARVE="ON", SPUTTER=.6))
c(K, "Void Gate", "dark", "Gated fuzz with a hard cut: crisp, dark staccato leads.", 128,
  P("void_fuzz", VOLUME=.45, FUZZ=.7, TONE=.35, CHARACTER="GATED", GATE=.6))
c(K, "Sub Fuzz Bass", "heavy", "Octave-down under a fuzz: bass-guitar weight from a guitar.", 90,
  P("sub_octaver", DRY=.4, OCT_M1=.8, OCT_M2=.3, TONE=.35), P("mud_fuzz", SUSTAIN=.5, TONE=.4, VOLUME=.45, VOICING="MODERN"))
c(K, "Lead Delay Drive", "classic", "Overdrive into a multi-head tape delay: the standard rock solo chain.", 120,
  P("orange_dist", DIST=.6, TONE=.55, LEVEL=.5, CLIPPING="ASYM"), P("tape_echo", TIME=.42, REPEATS=.38, ECHO=.35, HEADS="H1+3"), P("spring_tank", MIX=.18))
c(K, "Octave Lead", "synthetic", "A fuzz run through an octave-up bender for a screaming, synth-like lead.", 100,
  P("round_fuzz", FUZZ=.6, LEVEL=.45), P("pitch_bender", POSITION=0, MIX=.5, SHIFT="OCT UP", DRY="KEPT"), P("plate_hall", DECAY=.35, MIX=.2), output=0.67)

# ------------------------------------------------------------------------------------------------ Motion
K = "Motion"
c(K, "Slow Tremolo", "pulsing", "A smooth optical tremolo for slow chordal surf and soul.", 70,
  P("pulse_trem", RATE=.3, DEPTH=.6, TYPE="OPTO", WAVE="SINE"), P("spring_tank", MIX=.28, DECAY=.4))
c(K, "Harmonic Trem", "vintage", "A harmonic tremolo that swells the highs and lows against each other.", 76,
  P("pulse_trem", RATE=.4, DEPTH=.7, TYPE="HARMONIC", WAVE="TRI"), P("clean_delay", {"E.LEVEL": .2, "F.BACK": .2, "TIME": .4}, RANGE=1))
c(K, "Chop Gate", "choppy", "Square-wave tremolo locked to the tempo for a hard on/off stutter.", 120,
  P("pulse_trem", RATE=.7, DEPTH=.95, TYPE="BIAS", WAVE="SQUARE", TAP_DIV=1, LAG=.2))
c(K, "Script Phaser", "swirling", "A warm four-stage phaser: slow, vintage swirl behind a clean tone.", 80,
  P("phase_four", SPEED=.3, INTENSITY="SCRIPT", DEPTH=1, CENTRE=.65, FEEDBACK=.3))
c(K, "Block Phaser Hard", "intense", "An eight-stage phaser with feedback for jet-like, resonant sweeps.", 96,
  P("phase_four", SPEED=.45, INTENSITY="BLOCK", STAGES="8", FEEDBACK=.6, CENTRE=.6))
c(K, "Jet Sweep", "jet", "A deep flanger with high regeneration: the aeroplane sound on a held chord.", 100,
  P("jet_flanger", RATE=.2, WIDTH=.7, MANUAL=.5, REGEN=.7))
c(K, "Negative Flange", "hollow", "Negative-polarity flanging: a hollow, metallic comb with some bite.", 108,
  P("jet_flanger", RATE=.35, WIDTH=.55, MANUAL=.4, REGEN=.6, REGEN_POLARITY="NEGATIVE", FILTER_MATRIX="ON"))
c(K, "Slow Rotary", "organ", "A rotary speaker at its slow setting with a touch of drive.", 66,
  P("whirl_rotary", SPEED="SLOW", ACCEL=.4, DRIVE=.35, BALANCE=.5, DISTANCE=.6, MIX=1))
c(K, "Fast Rotary", "organ", "The rotary spun up to fast: shimmering leslie for a fuller, busier chord.", 120,
  P("whirl_rotary", SPEED="FAST", ACCEL=.3, DRIVE=.2, BALANCE=.45, DISTANCE=.4, CROSSOVER=.6))
c(K, "Vibrato Wobble", "seasick", "Pure vibrato with deep depth: a woozy, pitch-bent sound.", 72,
  P("chorale", RATE=.45, DEPTH=.7, OUTPUT="VIBRATO", DELAY=.6, AGE=.3))
c(K, "Chorus Ensemble", "lush", "A wide, slow ensemble chorus with a dual tap for pads and clean chords.", 84,
  P("chorale", RATE=.2, DEPTH=.6, DUAL_TAP="ON", AGE=.1, TONE=.55), P("plate_hall", DECAY=.35, MIX=.2))
c(K, "Ring Bells", "clangy", "A ring modulator at a high setting: metallic, bell-like clangs.", 100,
  P("ring_core", FREQ=.7, MIX=.5, DRIVE=.2, LFO_RATE=.3, LFO_AMT=0, WAVE="SINE", RANGE="HIGH"))
c(K, "Ring Warp", "alien", "A low ring mod with LFO wobble: robotic, unstable pitch.", 90,
  P("ring_core", FREQ=.35, MIX=.6, DRIVE=.3, LFO_RATE=.4, LFO_AMT=.5, WAVE="TRI", RANGE="LOW"))
c(K, "Pitchy Chorus", "dreamy", "A vibe in vibrato mode with drive: wobbly, bent-tape chorus.", 76,
  P("swirl_vibe", SPEED=.5, INTENSITY=.7, MODE="VIBRATO", VOLUME=.5, DRIVE=.35))

# ------------------------------------------------------------------------------------------------ Delay
K = "Delay"
c(K, "Tape Slap", "vintage", "A single short tape repeat: the 50s rockabilly slapback.", 120,
  P("tape_echo", TIME=.1, REPEATS=.08, ECHO=.45, HEADS="H2", WOW=.15, FLUTTER=.15))
c(K, "Dotted Eighth", "rhythmic", "A tempo-synced dotted-eighth echo that fills the gaps in a riff.", 112,
  P("clean_delay", {"E.LEVEL": .4, "F.BACK": .4, "TIME": .5, "SYNC": "DOT 1/8"}, RANGE=2, TONE=.6))
c(K, "Pingpong Cascade", "wide", "A bouncing stereo delay for wide, ambient picking.", 100,
  P("clean_delay", {"E.LEVEL": .45, "F.BACK": .5, "TIME": .45, "PING-PONG": "ON"}, RANGE=2, TONE=.55))
c(K, "Multi-Head Echo", "complex", "All three tape heads: a rhythmic cluster of repeats.", 96,
  P("tape_echo", TIME=.5, REPEATS=.45, ECHO=.5, HEADS="ALL", SATURATE=.4))
c(K, "Worn Tape Dub", "dark", "Dark, saturated tape delay with heavy wow, for dub chords.", 70,
  P("tape_echo", TIME=.6, REPEATS=.6, ECHO=.55, BASS=.4, TREBLE=.2, WOW=.5, FLUTTER=.4, SATURATE=.6, DROPOUT=.4))
c(K, "Bucket Brigade", "analog", "A dark, gritty analog delay with a bit of modulation on the repeats.", 90,
  P("bucket_echo", BLEND=.45, FEEDBACK=.5, DELAY=.5, RATE=.3, DEPTH=.35, AGE=.5))
c(K, "Bucket Chorus", "swishy", "The bucket delay in chorus mode: a swishy, short doubling.", 100,
  P("bucket_echo", BLEND=.5, FEEDBACK=.2, DELAY=.1, RATE=.3, DEPTH=.5, MODE="CHORUS"))
c(K, "Reverse Swell", "backwards", "Backwards echoes that swell into each note: reversed-solo effects.", 80,
  P("reverse_echo", TIME=.55, FEEDBACK=.35, MIX=.55, TONE=.6, MODE="REVERSE"))
c(K, "Reverse And Forward", "ghostly", "Both reversed and forward repeats at once: ghostly, doubled echoes.", 84,
  P("reverse_echo", TIME=.5, FEEDBACK=.45, MIX=.5, TONE=.5, MODE="BOTH", SMEAR=.4))
c(K, "Harmonised Echo", "bright", "Repeats that climb by an interval: a stepped-up, shimmering delay.", 90,
  P("interval_echo", {"INT 1": .75, "INT 2": .5}, MIX=.7, LPF=.6, REGEN=.6, TIME=.3, GLIDE=.1))
c(K, "Random Echoes", "glitchy", "Random-pitched, glitched repeats: unstable machine echoes.", 110,
  P("interval_echo", {"INT 1": .6, "INT 2": .4}, MIX=.55, REGEN=.6, TIME=.35, SMOOTH="GLITCH", STEP="ON"))
c(K, "Scan Collector", "tape-loop", "A memory echo that scans over its own loop: textural, evolving repeats.", 76,
  P("echo_collector", TIME=.5, REPEATS=.55, MIX=.75, SCAN=.5, SPREAD=.5, FILTER=.4, MEMORY="SCAN"))
c(K, "Overdub Memory", "layered", "Overdub memory: repeats build up as a layered loop.", 80,
  P("echo_collector", TIME=.55, REPEATS=.65, MIX=.5, FILTER=.5, MEMORY="OVERDUB"))
c(K, "Long Slap Echo", "long", "A single long, clean repeat for sparse, ambient single notes.", 60,
  P("clean_delay", {"E.LEVEL": .6, "F.BACK": 0, "TIME": .95}, RANGE=2, TONE=.5))

# ------------------------------------------------------------------------------------------------ Space
K = "Space"
c(K, "Spring Drip", "surf", "A big, splashy spring with boing: the surf reverb sound.", 130,
  P("spring_tank", DWELL=.8, TONE=.6, MIX=.5, DECAY=.6, TANK="LONG", DRIP=.8, BOING="ON"))
c("Clean Tone", "Short Tank", "tight", "A short, subtle spring: thickens a tone without noticeable reverb.", 110,
  P("spring_tank", DWELL=.35, TONE=.45, MIX=.2, DECAY=.2, TANK="SHORT", DRIP=.3))
c(K, "Plate Vocal", "smooth", "A bright plate with predelay: the studio vocal-style plate.", 96,
  P("plate_hall", DECAY=.35, SIZE=.6, DAMP=.7, PRE_DELAY=.35, MIX=.5, ROOM="PLATE"))
c(K, "Concert Hall", "big", "A long hall with a big size and gentle modulation.", 70,
  P("plate_hall", DECAY=.65, SIZE=.85, DAMP=.45, PRE_DELAY=.3, MIX=.35, ROOM="HALL", MOD=.5))
c(K, "Octave Shimmer", "angelic", "Reverb with octave-up shimmer: the glowing, ethereal tail.", 72,
  P("shimmer_cloud", DECAY=.6, SHIMMER=.55, TONE=.6, MIX=.45, INTERVAL="OCTAVE", SIZE=.7))
c(K, "Fifth Shimmer", "open", "Shimmer a fifth up: a more consonant, major-ish glow.", 68,
  P("shimmer_cloud", DECAY=.65, SHIMMER=.5, TONE=.5, MIX=.45, INTERVAL="FIFTH", SIZE=.7))
c(K, "Down Shimmer", "dark", "Octave-down shimmer: a dark, sinking reverb.", 60,
  P("shimmer_cloud", DECAY=.8, SHIMMER=.7, TONE=.3, MIX=.7, INTERVAL="OCT DOWN", SIZE=.85))
c(K, "Dream Wash", "dreamy", "A slow, huge wash: sustained washes behind sparse notes.", 56,
  P("slow_wash", DECAY=.75, MIX=.55, TONE=.5, SIZE=.8, MODE="DREAM", BLOOM=.5))
c(K, "Rise Wash", "swelling", "Reverb that blooms up after each note: a reverse-like rise.", 62,
  P("slow_wash", DECAY=.65, MIX=.7, TONE=.55, SIZE=.7, MODE="RISE", BLOOM=.9))
c(K, "Ducked Wash", "clear", "A huge wash that ducks under playing and swells back in the gaps.", 66,
  P("slow_wash", DECAY=.8, MIX=.7, TONE=.45, SIZE=.8, MODE="SWELL", BLOOM=.4, DUCK="ON"))
c(K, "Delay Into Reverb", "classic", "Delay feeding a reverb: repeats that dissolve into the space.", 90,
  P("dual_space", MIX=.45, TIME=.35, REVERB=.5, REPEATS=.45, ORDER="DLY>REV"))
c(K, "Parallel Space", "wide", "Delay and reverb side by side: separate, clear echoes in a hall.", 94,
  P("dual_space", MIX=.7, TIME=.45, REVERB=.75, REPEATS=.55, ORDER="PARALLEL", PING_PONG="ON"))

# ------------------------------------------------------------------------------------------------ Ambient
K = "Ambient"
c(K, "Bloom Pad", "evolving", "Boosted swells into a shimmer and echo: a ready-made sustained pad.", 64,
  P("gilded_boost", GAIN=.25), P("interval_echo", {"INT 1": .75}, MIX=.4, REGEN=.5), P("shimmer_cloud", MIX=.5, DECAY=.8))
c(K, "Drifting Tape", "worn", "A wobbling tape loss into a wash: a faded, nostalgic ambient bed.", 58,
  P("tape_loss", WOW=.5, FLUTTER=.4, SATURATE=.4, FAILURE=.35), P("slow_wash", MIX=.5, DECAY=.7))
c(K, "Granular Haze", "hazy", "A grain cloud with long grains and a hall: a smeared texture.", 60,
  P("grain_cloud", SIZE=.7, DENSITY=.5, PITCH=.5, SPRAY=.5, MIX=.6, FEEDBACK=.3), P("plate_hall", DECAY=.6, MIX=.35, ROOM="HALL"))
c(K, "Cloud Climb", "rising", "A grain cloud shifted an octave up with feedback: climbing, glittering texture.", 66,
  P("grain_cloud", SIZE=.45, DENSITY=.6, PITCH=.98, SPRAY=.5, MIX=.55, FEEDBACK=.5, PITCH_SCATTER=.3), P("slow_wash", MIX=.4, DECAY=.7))
c(K, "Frozen Particles", "static", "Very dense tiny grains with feedback: a near-frozen buzzing sustain.", 70,
  P("grain_cloud", SIZE=.15, DENSITY=.9, PITCH=.5, SPRAY=.3, MIX=.7, FEEDBACK=.6, SHAPE="TRI"))
c(K, "Slow Choir", "vocal", "Interval harmonies into a wash: a choir-like cluster from single notes.", 62,
  P("interval_harmony", {"VOICE 1": .79, "VOICE 2": .9}, LEVEL_1=.6, LEVEL_2=.5, DETUNE=.3, DRY=.6, QUALITY="SMOOTH"), P("slow_wash", MIX=.55, DECAY=.65, MODE="DREAM"))
c(K, "Swell Cathedral", "huge", "Swelling reverb behind a pitch-shifted halo for post-rock builds.", 68,
  P("slow_wash", DECAY=.85, MIX=.6, MODE="SWELL", BLOOM=.8), P("shimmer_cloud", DECAY=.8, MIX=.4, INTERVAL="OCT+FIFTH"))
c(K, "Warble Air", "airy", "Warbled vinyl pitch drift into a quiet shimmer: breathy ambient air.", 60,
  P("warble_vinyl", MIX=.8, RPM=.3, DEPTH=.4, WARP=.5), P("shimmer_cloud", DECAY=.7, MIX=.4, SHIMMER=.35, TONE=.7))
c(K, "Ocean Floor", "deep", "Sub-octave under a big wash: a deep underwater drone-like bed.", 50,
  P("sub_octaver", DRY=.35, OCT_M1=.7, OCT_M2=.5, TONE=.3), P("slow_wash", DECAY=.9, MIX=.55, TONE=.35, MODE="DREAM"), output=0.45)
c(K, "Looped Memory", "recurring", "A scanning echo memory into a hall: fragments that keep returning.", 72,
  P("echo_collector", TIME=.5, REPEATS=.3, MIX=.55, SCAN=.5, SPREAD=.6, MEMORY="SCAN", WORN=.5), P("plate_hall", DECAY=.7, MIX=.35, ROOM="HALL"))
c(K, "Glass Rain", "sparkling", "A bright grain cloud at a high pitch with sparse density: raindrop-like glitter.", 78,
  P("grain_cloud", SIZE=.12, DENSITY=.25, PITCH=.85, SPRAY=.9, MIX=.8, SHAPE="HANN"), P("shimmer_cloud", DECAY=.6, MIX=.35, TONE=.8))
c(K, "Pulse Haze", "pulsing", "A slow tremolo into a wash: a pulsing, breathing ambient bed.", 54,
  P("pulse_trem", RATE=.25, DEPTH=.7, TYPE="OPTO", WAVE="SINE", AUTO_PAN="ON"), P("slow_wash", DECAY=.75, MIX=.5, MODE="DREAM"))

# ------------------------------------------------------------------------------------------------ Lo-Fi
K = "Lo-Fi"
c(K, "Dusty Cassette", "nostalgic", "A ferric cassette with mild hiss and wow: the classic lo-fi bedroom tape.", 82,
  P("tape_loss", WOW=.35, SATURATE=.4, FAILURE=.15, FLUTTER=.3, MODEL="FERRIC", NOISE="MILD"))
c(K, "Chrome Tape", "clear", "Chrome tape with little noise: cleaner, brighter tape colour.", 96,
  P("tape_loss", WOW=.15, SATURATE=.3, FAILURE=0, FLUTTER=.15, MODEL="CHROME", NOISE="NONE"))
c(K, "Metal Tape Edge", "hard", "Metal-tape saturation for a tight, compressed, hot sound.", 100,
  P("tape_loss", WOW=.1, SATURATE=.7, FAILURE=0, FLUTTER=.1, MODEL="METAL", NOISE="NONE"))
c(K, "Worn Out Reel", "damaged", "Worn tape with dropouts and heavy noise: a sound at the end of its life.", 66,
  P("tape_loss", WOW=.55, SATURATE=.5, FAILURE=.7, FLUTTER=.6, MODEL="WORN", NOISE="HEAVY"))
c(K, "Tape Stop Fail", "unstable", "The tape fails to stop-and-start pitch: dive-bombs with a mind of their own.", 90,
  P("tape_loss", WOW=.45, SATURATE=.4, FAILURE=.5, FLUTTER=.3, MODEL="FERRIC", PERFORM="STOP", NOISE="MILD"))
c(K, "Bit Dust", "crunchy", "12-bit sampling with crackle: gritty sampler tone.", 90,
  P("crush_lofi", RATE=.7, BITS=.45, SURFACE=.5, WOW=.2, TONE=.55, MIX=1, NOISE="CRACKLE"))
c(K, "Crush Eight", "digital", "Aggressive decimation: 8-bit, low-rate aliasing with hiss.", 110,
  P("crush_lofi", RATE=.5, BITS=.2, SURFACE=.3, TONE=.7, MIX=.8, NOISE="HISS", RAW_ALIAS="ON"))
c(K, "Vinyl Memory", "warm", "Warble, dust and a filtered top: a worn record sound under the guitar.", 78,
  P("warble_vinyl", MIX=1, RPM=.4, DEPTH=.35, WARP=.6, LO_FI="ON", AGE=.4), P("crush_lofi", RATE=.85, BITS=.85, SURFACE=.6, MIX=.5, NOISE="DUST"))
c(K, "Wobbly 45", "seasick", "Deep warp and wow: a record on the wrong speed.", 70,
  P("warble_vinyl", MIX=1, RPM=.25, DEPTH=.8, WARP=.8, TAP_DIV="x2", WAVE_L="TRI", WAVE_R="SINE"))
c(K, "Lo-Fi Chorus Radio", "narrow", "A narrow-band, chorused radio tone with crackle and a bit of delay.", 100,
  P("crush_lofi", RATE=.3, BITS=.6, SURFACE=.4, TONE=.25, MIX=1, NOISE="HISS"), P("chorale", RATE=.3, DEPTH=.4, OUTPUT="CHORUS", AGE=.6), P("clean_delay", {"E.LEVEL": .2, "F.BACK": .2, "TIME": .5}, RANGE=1))
c(K, "Beat Tape Guitar", "chilled", "Warble, tape and a short spring: a chill beat-tape guitar chain.", 84,
  P("warble_vinyl", MIX=.85, RPM=.35, DEPTH=.3, WARP=.4), P("tape_loss", WOW=.3, SATURATE=.4, FAILURE=.1, MODEL="FERRIC", NOISE="MILD"), P("spring_tank", MIX=.18, DECAY=.3))
c(K, "Dub Machine", "heavy", "Tape saturation into a long worn echo: bass-heavy dub.", 72,
  P("tape_loss", WOW=.3, SATURATE=.6, FAILURE=.1, MODEL="WORN"), P("tape_echo", TIME=.55, REPEATS=.6, ECHO=.5, WOW=.4, SATURATE=.5), P("spring_tank", MIX=.25, DECAY=.5, TANK="LONG"))

# ------------------------------------------------------------------------------------------------ Pitch
K = "Pitch"
c(K, "Octave Down Bass", "heavy", "A clean octave below with the dry tone mostly out: instant bass from a guitar.", 100,
  P("sub_octaver", DRY=.1, OCT_M1=.9, OCT_M2=0, OCT_P1=0, TONE=.3, SENS=.5))
c(K, "Two Octaves Down", "huge", "Both sub-octaves: synthy, enormous low end.", 90,
  P("sub_octaver", DRY=.2, OCT_M1=.6, OCT_M2=.7, TONE=.25), output=0.6)
c(K, "Octave Up Shiver", "bright", "A blend of dry and octave-up: 12-string style brilliance.", 110,
  P("sub_octaver", DRY=.6, OCT_M1=0, OCT_M2=0, OCT_P1=.7, TONE=.6), output=0.65)
c(K, "Octave Stack", "full", "Octave up, dry and octave down in one: a three-octave organ-like thickness.", 96,
  P("sub_octaver", DRY=.6, OCT_M1=.5, OCT_P1=.5, TONE=.5), P("plate_hall", DECAY=.25, MIX=.15))
c(K, "Dive Bomb", "dramatic", "Whammy-style dive bomb on the position knob: a dramatic drop.", 130,
  P("pitch_bender", POSITION=.9, MIX=.9, GLIDE=.4, SHIFT="DIVE BOMB", DRY="MUTED"))
c(K, "Whammy Octave", "squealing", "An octave-up whammy with the dry tone: for sweeping squeals.", 120,
  P("pitch_bender", POSITION=.5, MIX=.7, GLIDE=.3, SHIFT="OCT UP", DRY="KEPT"))
c(K, "Fifth Up Lead", "harmonic", "A fifth above the dry tone: instant power-chord leads from single notes.", 108,
  P("pitch_bender", POSITION=1, MIX=.5, GLIDE=.1, SHIFT="5TH UP", DRY="KEPT"), P("orange_dist", DIST=.5, TONE=.55, LEVEL=.5))
c(K, "Harmony Thirds", "bright", "Two voices a third above and a fifth above: instant triad harmonies.", 108,
  P("interval_harmony", {"VOICE 1": .67, "VOICE 2": .79}, LEVEL_1=.6, LEVEL_2=.5, DETUNE=.15, DRY=.8, QUALITY="SMOOTH"))
c(K, "Detune Doubler", "thick", "Two voices a few cents apart: instant stereo doubling without the chorus sweep.", 100,
  P("interval_harmony", {"VOICE 1": .52, "VOICE 2": .48}, LEVEL_1=.6, LEVEL_2=.6, DETUNE=.5, DRY=.5, SPREAD=.8, STEREO=1))
c(K, "Pitch Scatter Cloud", "sprayed", "A pitch-scattered grain cloud: a blur of detuned fragments around each note.", 80,
  P("grain_cloud", SIZE=.35, DENSITY=.7, PITCH=.5, SPRAY=.6, MIX=.5, PITCH_SCATTER=.75))
c(K, "Down Grains", "slowed", "Grains an octave down: slowed, growling fragments.", 72,
  P("grain_cloud", SIZE=.5, DENSITY=.55, PITCH=0, SPRAY=.3, MIX=.7, FEEDBACK=.3, SHAPE="RAMP"))
c(K, "Octave Echo Up", "ethereal", "Echoes shifting up an octave on every repeat: a rising echo staircase.", 84,
  P("interval_echo", {"INT 1": 1, "INT 2": .5}, MIX=.5, LPF=.7, REGEN=.6, TIME=.45, GLIDE=.2))

# ------------------------------------------------------------------------------------------------ Filter
K = "Filter"
c(K, "Heel-Toe Wah", "vocal", "A vintage wah set up for manual sweeps: funk and rock rhythm.", 110,
  P("cry_wah", POSITION=.5, RESONANCE=.55, VOLUME=.5, VOICE="VINTAGE", SOURCE="PEDAL"))
c(K, "Modern Wah Bite", "sharp", "Modern voicing: a narrower, harder wah for lead lines.", 120,
  P("cry_wah", POSITION=.6, RESONANCE=.75, VOLUME=.5, VOICE="MODERN", SOURCE="PEDAL"), P("orange_dist", DIST=.45, TONE=.5, LEVEL=.5))
c(K, "Bass Wah", "low", "A bass-voiced wah that keeps the low end intact.", 100,
  P("cry_wah", POSITION=.4, RESONANCE=.5, VOLUME=.5, VOICE="BASS", SOURCE="PEDAL"))
c(K, "Auto Wah LFO", "rhythmic", "A wah swept by a tempo LFO: hands-free, rhythmic filter sweeps.", 116,
  P("cry_wah", POSITION=.5, RESONANCE=.65, VOLUME=.5, SOURCE="LFO", LFO_RATE=.5), output=0.66)
c(K, "Envelope Wah", "funky", "A wah that follows how hard you play: the classic funk quack.", 108,
  P("cry_wah", POSITION=.5, RESONANCE=.7, VOLUME=.5, SOURCE="ENVELOPE", SENS=.6), P("squeeze_comp", SENSITIVITY=.55), output=0.66)
c(K, "Duck Quack", "funky", "A low-pass envelope filter with sweep up: a classic funky quack.", 104,
  P("quack_filter", SENSITIVITY=.6, PEAK=.6, FREQ=.35, DECAY=.4, MIX=1, FILTER="LOW-PASS", SWEEP="UP"))
c(K, "Down Sweep Band", "vowel", "A band-pass sweeping down on each note: an 'oww' vowel shape.", 98,
  P("quack_filter", SENSITIVITY=.65, PEAK=.7, FREQ=.5, DECAY=.35, MIX=1, FILTER="BAND-PASS", SWEEP="DOWN"))
c(K, "High-Pass Snap", "thin", "A high-pass envelope filter: thin, snappy, hi-hat-like picking.", 120,
  P("quack_filter", SENSITIVITY=.55, PEAK=.5, FREQ=.45, DECAY=.4, MIX=.5, FILTER="HIGH-PASS", SWEEP="UP"))
c(K, "Slow Envelope Bloom", "vocal", "A long-decay quack filter: slow, vowel-like bloom after each note.", 80,
  P("quack_filter", SENSITIVITY=.6, PEAK=.5, FREQ=.25, DECAY=.85, MIX=1, FILTER="LOW-PASS", SWEEP="UP", RANGE=.8), P("plate_hall", DECAY=.35, MIX=.2))
c(K, "Funk Machine", "tight", "Compressor, quack filter and a phaser: a self-contained funk rhythm rig.", 104,
  P("squeeze_comp", SENSITIVITY=.3, OUTPUT=.45, ATTACK="FAST"), P("quack_filter", SENSITIVITY=.5, PEAK=.5, FREQ=.4, DECAY=.5, MIX=.55), P("phase_four", SPEED=.35, INTENSITY="SCRIPT", DEPTH=.6))
c(K, "Wah Echo Space", "psychedelic", "A pedal wah into echo and spring: wah-drenched psychedelia.", 94,
  P("cry_wah", POSITION=.55, RESONANCE=.6, VOLUME=.5, MIX=.9), P("tape_echo", TIME=.45, REPEATS=.4, ECHO=.4), P("spring_tank", MIX=.3))
c(K, "Ring And Quack", "robotic", "A ring modulator followed by an envelope filter: robotic, vocal mutations.", 100,
  P("ring_core", FREQ=.45, MIX=.5, DRIVE=.2, LFO_RATE=.3, LFO_AMT=.2), P("quack_filter", SENSITIVITY=.6, PEAK=.6, DECAY=.5, MIX=.5), output=.8)

# ------------------------------------------------------------------------------------------------ Experimental
K = "Experimental"
c(K, "Broken Radio", "glitchy", "Crush, sputtering fuzz and a random-glitch echo: a failing transmission.", 100,
  P("void_fuzz", VOLUME=.45, FUZZ=.5, TONE=.5, CHARACTER="GATED", STARVE="ON", SPUTTER=.8), P("crush_lofi", RATE=.35, BITS=.4, MIX=.7, NOISE="HISS"), P("interval_echo", {"INT 1": .6, "INT 2": .45}, SMOOTH="GLITCH", MIX=.4, REGEN=.5))
c(K, "Machine Choir", "robotic", "Ring mod, harmony and a wash: an artificial choir.", 76,
  P("ring_core", FREQ=.3, MIX=.4, DRIVE=.2, LFO_RATE=.2, LFO_AMT=.3), P("interval_harmony", {"VOICE 1": .67, "VOICE 2": .83}, LEVEL_1=.5, LEVEL_2=.5, DRY=.5), P("slow_wash", MIX=.5, DECAY=.7))
c(K, "Pitch Spiral", "dizzy", "Repeats that glide in pitch while a phaser sweeps: a dizzying spiral.", 88,
  P("interval_echo", {"INT 1": .8, "INT 2": .25}, MIX=.55, REGEN=.7, TIME=.4, GLIDE=.7, MODULATION="ON"), P("phase_four", SPEED=.5, INTENSITY="BLOCK", STAGES="8", FEEDBACK=.5))
c(K, "Tape Collapse", "decaying", "A failing tape and an endless scan: audio that appears to dissolve.", 60,
  P("tape_loss", WOW=.7, FLUTTER=.7, FAILURE=.8, SATURATE=.5, MODEL="WORN", PERFORM="FAIL", NOISE="HEAVY"), P("echo_collector", TIME=.5, REPEATS=.3, SCAN=.5, MEMORY="SCAN", WORN=.8))
c(K, "Metal Bell Cloud", "metallic", "A ring modulator into a grain cloud: metallic sparkle.", 92,
  P("ring_core", FREQ=.8, MIX=.55, DRIVE=.1, WAVE="SQUARE", RANGE="HIGH"), P("grain_cloud", SIZE=.3, DENSITY=.6, PITCH=.6, SPRAY=.5, MIX=.5))
c(K, "Stutter Gate", "stuttering", "A square-wave tremolo in front of a reverse echo: stuttering, backwards chops.", 128,
  P("pulse_trem", RATE=.8, DEPTH=1, WAVE="SQUARE", TYPE="BIAS", TAP_DIV=3, LAG=.1), P("reverse_echo", TIME=.3, FEEDBACK=.4, MIX=.5, MODE="FORWARD"))
c(K, "Fuzz Rotary Wall", "swirling", "Fuzz through a fast rotary: a sustaining, spinning wall of sound.", 96,
  P("wall_fuzz", SUSTAIN=.7, TONE=.45, VOLUME=.45, MIDS=.5), P("whirl_rotary", SPEED="FAST", DRIVE=.4, MIX=.9))
c(K, "Frozen Fragments", "static", "A memory echo that overdubs into a dense grain cloud: frozen, accumulating fragments.", 66,
  P("echo_collector", TIME=.45, REPEATS=.75, MIX=.5, MEMORY="OVERDUB", FILTER=.35), P("grain_cloud", SIZE=.4, DENSITY=.8, PITCH=.5, SPRAY=.6, MIX=.55, FEEDBACK=.5))
c(K, "Lunar Surface", "barren", "Octave-down, bitcrush and a long spring: a barren, echoing landscape.", 56,
  P("sub_octaver", DRY=.3, OCT_M1=.6, OCT_M2=.3, TONE=.3), P("crush_lofi", RATE=.45, BITS=.5, MIX=.6, NOISE="HISS"), P("spring_tank", DWELL=.9, MIX=.5, DECAY=.8, TANK="LONG"), output=0.67)
c(K, "Backwards Choir", "ghostly", "Reverse echo through a harmoniser and a hall: a ghostly backward choir.", 70,
  P("reverse_echo", TIME=.6, FEEDBACK=.5, MIX=.6, MODE="REVERSE"), P("interval_harmony", {"VOICE 1": .71, "VOICE 2": .88}, LEVEL_1=.5, LEVEL_2=.4, DRY=.4), P("plate_hall", DECAY=.6, MIX=.4, ROOM="HALL"))
c(K, "Wobble Dub Siren", "alarm", "A ring modulator with a strong LFO through a dub echo: siren-like sweeps.", 74,
  P("ring_core", FREQ=.55, MIX=.7, LFO_RATE=.2, LFO_AMT=.9, WAVE="SINE"), P("tape_echo", TIME=.5, REPEATS=.4, ECHO=.6, WOW=.3))
c(K, "Sputter Drone", "buzzing", "A starved fuzz into a long shimmer: a droning, sputtering bed.", 62,
  P("void_fuzz", VOLUME=.7, FUZZ=.85, TONE=.4, CHARACTER="FUZZ", STARVE="ON", SPUTTER=.4), P("shimmer_cloud", DECAY=.8, MIX=.5, INTERVAL="OCT DOWN"), output=.55)

# ------------------------------------------------------------------------------------------------ Utility
K = "Utility"
c(K, "Level Rider", "transparent", "A limiter-style opto that evens out peaks without changing the tone.", 100,
  P("opto_level", PEAK_REDUCTION=.45, GAIN=.5, MODE="LIMIT", TUBE_COLOUR="OFF"), output=0.64)
c(K, "Parallel Squeeze", "natural", "A compressor blended with the dry signal: sustain with the attack kept.", 100,
  P("squeeze_comp", OUTPUT=.4, SENSITIVITY=.35, ATTACK="FAST", BLEND=.5, RATIO=.4))
c(K, "Clean Boost Plus", "clean", "A clean boost with no tone change: a level lift for solos.", 100,
  P("gilded_boost", GAIN=.45, TREBLE=.5, BASS=.5, OUTPUT=.55))
c(K, "Treble Tilt", "airy", "A treble-heavy boost and gentle limiter: more sparkle at the top, no added drive.", 100,
  P("gilded_boost", GAIN=.3, TREBLE=.8, BASS=.4), P("opto_level", PEAK_REDUCTION=.3, GAIN=.5, MODE="LIMIT", HF_EMPHASIS=.5), output=0.65)
c(K, "Bass Sweetener", "full", "Bass-friendly compression and a touch of drive: bass-guitar polish.", 100,
  P("opto_level", PEAK_REDUCTION=.55, GAIN=.5, MODE="COMPRESS"), P("amber_drive", DRIVE=.2, TONE=.4, LEVEL=.5, BASS_CUT="OFF"))
c(K, "Tame The Fuzz", "controlled", "A fuzz with a limiter after it so spikes stay tamed for recording.", 100,
  P("round_fuzz", FUZZ=.6, LEVEL=.45), P("opto_level", PEAK_REDUCTION=.6, GAIN=.45, MODE="LIMIT"), output=0.66)
c(K, "Micro Chorus Width", "wide", "A very light chorus for a touch of stereo width on any source.", 100,
  P("chorale", RATE=.2, DEPTH=.15, OUTPUT="CHORUS", DELAY=.3, DUAL_TAP="ON", AGE=0), width=.9)
c(K, "Room Glue", "cohesive", "A tiny room reverb at a low mix to blend a dry DI into a mix.", 100,
  P("plate_hall", DECAY=.08, SIZE=.15, DAMP=.4, PRE_DELAY=0, MIX=.15, ROOM="ROOM"))
c(K, "Mono Squeeze", "mono", "Compression with the board set to mono, to check a source or feed a mono amp.", 100,
  P("squeeze_comp", SENSITIVITY=.3, OUTPUT=.4, ATTACK="FAST"), out_mode=0, output=.6)

out = {
    "app": "pedalboard",
    "categories": list(dict.fromkeys(p["category"] for p in PRESETS)),
    "presets": PRESETS,
}
path = os.path.join(HERE, "..", "assets", "presets", "pedalboard.json")
open(path, "w").write(json.dumps(out, indent=1))
cnt = {}
for p in PRESETS:
    cnt[p["category"]] = cnt.get(p["category"], 0) + 1
print(len(PRESETS), cnt)
