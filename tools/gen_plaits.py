#!/usr/bin/env python3
"""Writes assets/presets/plaits.json: the Plaits factory bank (generic preset path, stock firmware).

A preset names an engine and the three engine knobs by position (Harmonics, Timbre, Morph); the generator turns them into
the engine's own labels (the knobs are renamed per engine) and applies the Engine first (`first` in the bank).
Outer ADSR: attack up to 1 s, decay and release up to 2 s, sustain a level. Octave -4..4.
"""
import json, sys

ENGINES = ["VA VCF", "Phase Dist", "6-OP FM A", "6-OP FM B", "6-OP FM C", "Wave Terrain", "String Machine", "Chiptune", "Virtual Analog",
           "Waveshaper", "FM", "Grain", "Additive", "Wavetable", "Chord", "Speech", "Swarm", "Noise", "Particle", "String", "Modal",
           "Bass Drum", "Snare Drum", "Hi-Hat"]
KNOBS = [["Detune", "Cutoff", "Resonance"], ["Mod Shape", "PD Amount", "Asymmetry"], ["Patch", "Index", "Mod"], ["Patch", "Index", "Mod"],
         ["Patch", "Index", "Mod"], ["Path Shape", "Eccentricity", "Center"], ["Chord", "Ensemble", "Filter"], ["Waveform", "Arp Pattern", "Envelope"],
         ["Detune", "Pulse W/Sync", "Tri->Saw"], ["Waveform", "Fold Amount", "Asymmetry"], ["Ratio", "Index", "Feedback"], ["Formant", "Density", "Shape"],
         ["Partial Count", "Tilt", "Organ/Formant"], ["Bank", "Row", "Column"], ["Chord Type", "Voicing", "Wave/Timbre"],
         ["Phoneme/Word", "Species", "Prosody/Speed"], ["Swarm Size", "Detune", "Sync"], ["Filter Type", "Cutoff", "Resonance"],
         ["Density", "Filter Freq", "Spread"], ["Inharmonicity", "Brightness", "Position"], ["Inharmonicity", "Brightness", "Position"],
         ["Tone/Overdrive", "Attack/Punch", "Decay"], ["Tone Balance", "Snappy/Noise", "Decay"], ["Noise Type", "Tone/Metallic", "Decay"]]
CATS = ["Bass", "Lead", "Pad & Strings", "Keys & Plucks", "Bells & Mallets", "Voice & Speech", "Chords", "Drums", "Noise & Texture", "Arp & Rhythm", "FM Patches"]
presets, names = [], set()


def P(cat, name, char, purpose, engine, h=0.5, t=0.5, m=0.5, o=0, a=0.0, d=0.5, s=1.0, r=0.3, col=0.5, arp=None):
    assert cat in CATS, cat
    assert len(name) <= 24 and name not in names, name
    assert len(purpose) >= 24 and purpose.endswith('.'), name
    names.add(name)
    e = ENGINES.index(engine)
    k = KNOBS[e]
    v = {"Firmware": 0.0, "Engine": e / 23, k[0]: h, k[1]: t, k[2]: m, "Attack": a, "Decay": d, "Sustain": s, "Release": r, "Colour": col, "Octave": (o + 4) / 8}
    if arp:
        rate_hz, pat = arp
        v.update({"Arp": 1.0, "Arp Rate": (rate_hz - 0.5) / 29.5, "Arp Pattern": pat / 3})
    presets.append(dict(name=name, category=cat, character=char, purpose=purpose, values={x: round(y, 6) for x, y in v.items()}))


# ---- Bass ----
P("Bass", "Sub Saw Low", "round", "A saw through a closed low-pass two octaves down: a soft root for slow tunes.", "VA VCF", 0.5, 0.25, 0.2, -2, d=0.3, s=0.9, r=0.15)
P("Bass", "Resonant Bass Hit", "squelchy", "A resonant low-pass bass with a short decay: bouncy eighth notes.", "VA VCF", 0.4, 0.4, 0.65, -2, d=0.12, s=0.2, r=0.1)
P("Bass", "Pulse Bass", "hollow", "A narrow pulse down low: a hollow, woody bass line.", "Virtual Analog", 0.3, 0.2, 0.2, -2, d=0.2, s=0.5, r=0.12)
P("Bass", "Fat Detuned Bass", "fat", "Two detuned saws two octaves down: a wide, thick bass for sustained notes.", "Virtual Analog", 0.65, 0.8, 0.9, -2, d=0.4, s=0.9, r=0.2)
P("Bass", "Folded Bass", "growling", "The waveshaper with the fold pushed: a growling, harmonically rich bass.", "Waveshaper", 0.2, 0.7, 0.4, -2, d=0.25, s=0.6, r=0.15)
P("Bass", "FM Sub Bass", "clean", "Simple two-operator FM at a low ratio: a clean, deep sub.", "FM", 0.25, 0.25, 0.1, -2, d=0.3, s=0.9, r=0.15)
P("Bass", "Phase Distortion Bass", "vintage", "Phase distortion with a moderate amount: a vintage, nasal bass.", "Phase Dist", 0.4, 0.55, 0.4, -2, d=0.2, s=0.5, r=0.12)
P("Bass", "Wavetable Sub", "smooth", "A low wavetable row with the first column: a smooth, sine-like sub.", "Wavetable", 0.05, 0.05, 0.05, -2, d=0.3, s=1.0, r=0.15)
P("Bass", "String Bass Pluck", "acoustic", "The string model an octave down: a plucked upright-style bass note.", "String", 0.3, 0.7, 0.5, -1, d=0.5, s=0.0, r=0.3)
P("Bass", "Swarm Sub", "heavy", "A tight swarm of saws two octaves down: a heavy, buzzing bass.", "Swarm", 0.2, 0.3, 0.2, -2, d=0.3, s=0.9, r=0.15)
# ---- Lead ----
P("Lead", "Bright Saw Lead", "bold", "A filtered saw with a little resonance: the default solo voice.", "VA VCF", 0.5, 0.75, 0.35, 0, d=0.4, s=0.9, r=0.25)
P("Lead", "Sync Lead", "cutting", "A virtual-analogue sync sweep: a cutting, vocal lead.", "Virtual Analog", 0.5, 0.8, 0.5, 0, d=0.4, s=0.9, r=0.2)
P("Lead", "Detuned Super Lead", "wide", "Detuned saws with the colour opened: a wide, trance-style lead.", "Virtual Analog", 0.8, 0.5, 0.9, 0, d=0.4, s=0.9, r=0.3)
P("Lead", "Square Wave Lead", "round", "A pulse near 50%: a rounded, flute-like lead.", "Virtual Analog", 0.2, 0.5, 0.5, 0, d=0.4, s=0.9, r=0.25)
P("Lead", "Phase Lead", "nasal", "Phase distortion with the asymmetry raised: a nasal, vintage lead.", "Phase Dist", 0.5, 0.7, 0.7, 0, d=0.4, s=0.9, r=0.25)
P("Lead", "FM Lead", "glassy", "FM at a harmonic ratio with some feedback: a glassy, singing lead.", "FM", 0.5, 0.55, 0.45, 0, d=0.4, s=0.9, r=0.25)
P("Lead", "Wavefold Lead", "buzzing", "The waveshaper at its middle fold: a buzzing, reedy lead.", "Waveshaper", 0.6, 0.55, 0.5, 0, d=0.4, s=0.9, r=0.25)
P("Lead", "Wavetable Lead", "digital", "A wavetable row with a bright column: a clear, digital lead.", "Wavetable", 0.5, 0.7, 0.8, 0, d=0.4, s=0.9, r=0.25)
P("Lead", "Chip Lead", "retro", "The chiptune engine, plain: an 8-bit melody voice.", "Chiptune", 0.5, 0.2, 0.7, 0, d=0.4, s=0.9, r=0.15)
P("Lead", "Swarm Lead", "thick", "A swarm of saws with moderate detune: a thick unison lead.", "Swarm", 0.5, 0.35, 0.3, 0, d=0.4, s=0.9, r=0.3)
# ---- Pad & Strings ----
P("Pad & Strings", "String Machine Pad", "lush", "The string-machine engine with full ensemble: a lush, chorused pad.", "String Machine", 0.3, 0.8, 0.6, 0, a=0.35, d=0.5, s=0.9, r=0.6)
P("Pad & Strings", "Solina Swell", "vintage", "String machine with a slow attack: a vintage swell for chord beds.", "String Machine", 0.45, 0.9, 0.4, 0, a=0.6, d=0.5, s=1.0, r=0.8)
P("Pad & Strings", "Swarm Pad", "wide", "A big, slowly rising swarm: a wide wash of saws.", "Swarm", 0.8, 0.45, 0.2, 0, a=0.5, d=0.5, s=1.0, r=0.8)
P("Pad & Strings", "Soft Saw Pad", "warm", "Two slightly detuned saws through a low-pass: a warm, slow pad.", "VA VCF", 0.6, 0.45, 0.2, 0, a=0.4, d=0.5, s=1.0, r=0.7)
P("Pad & Strings", "Additive Organ Pad", "organic", "Additive partials with an organ tilt and a slow rise: a breathing pad.", "Additive", 0.5, 0.4, 0.7, 0, a=0.4, d=0.5, s=1.0, r=0.7)
P("Pad & Strings", "Additive Choir Pad", "vocal", "Additive partials with a formant tilt and a slow rise: a choir-like pad.", "Additive", 0.7, 0.6, 0.9, 0, a=0.5, d=0.5, s=1.0, r=0.7)
P("Pad & Strings", "Grain Cloud Pad", "shimmering", "Grain formants with a long rise: a shimmering, vocal-tinged pad.", "Grain", 0.3, 0.5, 0.6, 0, a=0.5, d=0.5, s=1.0, r=0.8)
P("Pad & Strings", "Chord Wash", "harmonic", "The chord engine with a slow attack: a full chord from a single key, swelling in.", "Chord", 0.25, 0.4, 0.6, 0, a=0.5, d=0.5, s=1.0, r=0.8)
P("Pad & Strings", "Dark Drone Pad", "dark", "A low-pass saw an octave down with a long release: a dark bed.", "VA VCF", 0.45, 0.4, 0.3, -1, a=0.6, d=0.5, s=1.0, r=0.9)
P("Pad & Strings", "Glass Pad", "glassy", "FM with a high ratio and a slow rise: a cold, glassy pad.", "FM", 0.7, 0.35, 0.2, 0, a=0.5, d=0.5, s=1.0, r=0.8)
# ---- Keys & Plucks ----
P("Keys & Plucks", "Pluck Saw", "snappy", "A saw with a fast decay and no sustain: a classic synth pluck.", "VA VCF", 0.5, 0.65, 0.3, 0, d=0.1, s=0.0, r=0.1)
P("Keys & Plucks", "Resonant Pluck", "bubbly", "A resonant filter with a fast decay: a bubbly, rubbery pluck.", "VA VCF", 0.5, 0.5, 0.75, 0, d=0.08, s=0.0, r=0.08)
P("Keys & Plucks", "String Pluck", "natural", "The string model struck: a plucked guitar-like string.", "String", 0.15, 0.55, 0.4, 0, d=0.35, s=0.0, r=0.3)
P("Keys & Plucks", "Harp Pluck", "bright", "The string model with higher brightness: a harp-like pluck.", "String", 0.1, 0.8, 0.6, 1, d=0.4, s=0.0, r=0.4)
P("Keys & Plucks", "FM Electric Piano", "warm", "Two-operator FM with a quick fall: an electric-piano-like key.", "FM", 0.5, 0.35, 0.1, 0, d=0.3, s=0.0, r=0.3)
P("Keys & Plucks", "Clav Pulse", "funky", "A narrow pulse with a short decay: a funky clavinet-style key.", "Virtual Analog", 0.35, 0.25, 0.3, 0, d=0.08, s=0.0, r=0.08)
P("Keys & Plucks", "Wavetable Keys", "soft", "A wavetable with a soft decay: a gentle, rounded keyboard.", "Wavetable", 0.4, 0.4, 0.3, 0, d=0.25, s=0.0, r=0.3)
P("Keys & Plucks", "Pluck Fold", "metallic", "The waveshaper with a fast decay: a metallic, folded pluck.", "Waveshaper", 0.3, 0.6, 0.5, 0, d=0.1, s=0.0, r=0.1)
P("Keys & Plucks", "Phase Pluck", "tight", "Phase distortion with a very short decay: a tight, nasal pluck.", "Phase Dist", 0.45, 0.45, 0.5, 0, d=0.07, s=0.0, r=0.08)
P("Keys & Plucks", "Additive Keys", "organ-like", "Few partials with a quick fall: a soft, organ-like key tone.", "Additive", 0.4, 0.5, 0.8, 0, d=0.2, s=0.0, r=0.2)
# ---- Bells & Mallets ----
P("Bells & Mallets", "Modal Bell", "ringing", "The modal engine with inharmonicity raised: a struck bell.", "Modal", 0.7, 0.65, 0.4, 1, d=0.6, s=0.0, r=0.8)
P("Bells & Mallets", "Marimba Bar", "woody", "The modal engine with low inharmonicity and a short decay: a marimba bar.", "Modal", 0.15, 0.4, 0.3, 0, d=0.2, s=0.0, r=0.3)
P("Bells & Mallets", "Vibraphone Bar", "mellow", "The modal engine, mellow and longer: a vibraphone-like bar.", "Modal", 0.2, 0.55, 0.5, 1, d=0.5, s=0.0, r=0.7)
P("Bells & Mallets", "Glockenspiel", "sparkling", "The modal engine two octaves up with high brightness: a glockenspiel.", "Modal", 0.4, 0.9, 0.5, 2, d=0.4, s=0.0, r=0.5)
P("Bells & Mallets", "FM Glass Bell", "glassy", "FM at a high ratio and moderate index: a thin glass bell.", "FM", 0.85, 0.5, 0.15, 1, d=0.5, s=0.0, r=0.7)
P("Bells & Mallets", "Tubular Chime", "deep", "The modal engine with strong inharmonicity, low and long: a tubular bell.", "Modal", 0.8, 0.6, 0.5, -1, d=0.8, s=0.0, r=1.0)
P("Bells & Mallets", "Kalimba Tine", "plucky", "The modal engine with a short decay and mid brightness: a thumb-piano tine.", "Modal", 0.3, 0.7, 0.35, 1, d=0.25, s=0.0, r=0.4)
P("Bells & Mallets", "Steel Pan", "tropical", "Modal with moderate inharmonicity and a quick fall: a steel-pan note.", "Modal", 0.5, 0.7, 0.45, 0, d=0.3, s=0.0, r=0.4)
P("Bells & Mallets", "Wave Terrain Bell", "inharmonic", "A wave-terrain path with high eccentricity: a metallic, inharmonic bell.", "Wave Terrain", 0.7, 0.8, 0.5, 1, d=0.5, s=0.0, r=0.7)
# ---- Voice & Speech ----
P("Voice & Speech", "Speech Low Phoneme", "open", "The speech engine with its phoneme knob near the bottom: a held open sound.", "Speech", 0.05, 0.5, 0.5, 0, d=0.5, s=1.0, r=0.25)
P("Voice & Speech", "Speech Mid Phoneme", "mid", "The speech engine with its phoneme knob at the middle: a held mid sound.", "Speech", 0.3, 0.5, 0.5, 0, d=0.5, s=1.0, r=0.25)
P("Voice & Speech", "Speech High Phoneme", "closed", "The speech engine with its phoneme knob high: a held, closed sound.", "Speech", 0.55, 0.5, 0.5, 0, d=0.5, s=1.0, r=0.25)
P("Voice & Speech", "Speech Words", "talking", "The speech engine in its word range: short robot words per key.", "Speech", 0.85, 0.5, 0.5, 0, d=0.5, s=1.0, r=0.25)
P("Voice & Speech", "Speech Deep Voice", "deep", "The speech engine with a low-species timbre an octave down: a deep, vocal drone.", "Speech", 0.3, 0.2, 0.5, -1, d=0.5, s=1.0, r=0.3)
P("Voice & Speech", "Speech High Voice", "bright", "The speech engine with a high-species timbre: a thin, forward voice.", "Speech", 0.3, 0.85, 0.5, 1, d=0.5, s=1.0, r=0.25)
P("Voice & Speech", "Grain Formant Choir", "choral", "Grain formants at a vowel-like ratio: a choir of grains.", "Grain", 0.4, 0.6, 0.5, 0, a=0.15, d=0.5, s=1.0, r=0.4)
P("Voice & Speech", "Formant Lead Voice", "vocal", "Grain formants with high density: a smooth, sung lead.", "Grain", 0.6, 0.85, 0.4, 0, d=0.5, s=1.0, r=0.3)
P("Voice & Speech", "Organ Formant", "reedy", "Additive partials shaped as a formant: a reedy, vocal-organ tone.", "Additive", 0.55, 0.5, 0.95, 0, d=0.5, s=1.0, r=0.25)
# ---- Chords ----
P("Chords", "Octave Stack", "hollow", "The chord engine's first chord: sustained stacked octaves, a hollow organ-like tone.", "Chord", 0.0, 0.2, 0.2, 0, d=0.5, s=1.0, r=0.3)
P("Chords", "Power Fifth", "strong", "A fifth chord an octave down, bright and sustained: a power chord from one key.", "Chord", 0.1, 0.5, 0.9, -1, d=0.5, s=1.0, r=0.3)
P("Chords", "Suspended Open", "open", "A suspended chord rising slowly: an unresolved, open swell from one key.", "Chord", 0.2, 0.5, 0.4, 0, a=0.5, d=0.5, s=1.0, r=0.8)
P("Chords", "Minor Triad", "sad", "A minor chord as a short stab: a staccato minor hit from one key.", "Chord", 0.3, 0.5, 0.4, 0, d=0.1, s=0.0, r=0.1)
P("Chords", "Minor Seventh", "mellow", "A minor seventh an octave up with a soft fall: a jazzy, plucked chord.", "Chord", 0.4, 0.5, 0.8, 1, d=0.3, s=0.0, r=0.4)
P("Chords", "Major Seventh", "dreamy", "A major seventh, low and long: a dreamy, warm major chord.", "Chord", 0.7, 0.5, 0.1, -1, a=0.2, d=0.5, s=1.0, r=0.6)
P("Chords", "Major Triad", "happy", "A major chord, very short: a bright, staccato major hit.", "Chord", 0.95, 0.5, 0.9, 1, d=0.06, s=0.0, r=0.05)
P("Chords", "Dorian Stab", "stabby", "A minor-ninth-flavoured chord with a fast decay: a classic synth stab.", "Chord", 0.5, 0.5, 0.5, 0, d=0.15, s=0.0, r=0.1)
P("Chords", "String Machine Chord", "vintage", "The string-machine engine on a major seventh: an ensemble chord.", "String Machine", 0.55, 0.7, 0.5, 0, d=0.5, s=0.9, r=0.4)
# ---- Drums ----
P("Drums", "Kick Deep", "deep", "A long, low bass drum: an 808-style kick.", "Bass Drum", 0.3, 0.4, 0.7, -1, d=0.3, s=0.0, r=0.2)
P("Drums", "Kick Punch", "punchy", "A bass drum with strong attack: a tight, punchy kick.", "Bass Drum", 0.6, 0.9, 0.35, 0, d=0.2, s=0.0, r=0.1)
P("Drums", "Kick Drive", "hard", "A bass drum with overdrive: a hard, distorted kick.", "Bass Drum", 0.9, 0.7, 0.5, 0, d=0.25, s=0.0, r=0.15)
P("Drums", "Snare Crisp", "crisp", "A snare with a balanced tone and snappy noise: an all-round snare.", "Snare Drum", 0.5, 0.7, 0.35, 0, d=0.2, s=0.0, r=0.15)
P("Drums", "Snare Fat", "fat", "A snare with a stronger body and a longer tail: a fat backbeat.", "Snare Drum", 0.75, 0.5, 0.6, 0, d=0.3, s=0.0, r=0.2)
P("Drums", "Rim Shot", "dry", "A snare with all tone and a very short decay: a dry rim shot.", "Snare Drum", 0.95, 0.2, 0.1, 0, d=0.1, s=0.0, r=0.05)
P("Drums", "Hat Closed", "tight", "A hi-hat with a very short decay: a closed hat.", "Hi-Hat", 0.5, 0.7, 0.1, 0, d=0.05, s=0.0, r=0.05)
P("Drums", "Hat Open", "sizzling", "A hi-hat with a long decay: an open hat.", "Hi-Hat", 0.5, 0.7, 0.55, 0, d=0.3, s=0.0, r=0.2)
P("Drums", "Hat Metallic", "metallic", "A hi-hat with a metallic tone and medium decay: a ride-like tick.", "Hi-Hat", 0.2, 0.95, 0.35, 0, d=0.2, s=0.0, r=0.15)
P("Drums", "Tom Low", "round", "The modal engine tuned low with a quick fall: a floor tom.", "Modal", 0.1, 0.35, 0.5, -2, d=0.2, s=0.0, r=0.2)
P("Drums", "Tom Mid", "tonal", "The modal engine an octave higher: a rack tom.", "Modal", 0.1, 0.4, 0.5, -1, d=0.2, s=0.0, r=0.2)
P("Drums", "Clap Noise", "snappy", "Filtered noise with a very short decay: a clap-like burst.", "Noise", 0.4, 0.55, 0.3, 0, d=0.07, s=0.0, r=0.06)
# ---- Noise & Texture ----
P("Noise & Texture", "White Noise Burst", "harsh", "A broad noise with the filter open and a short decay: a one-shot hiss.", "Noise", 0.5, 0.9, 0.2, 3, d=0.15, s=0.0, r=0.15)
P("Noise & Texture", "Wind Bed", "airy", "A band of noise with a slow attack: a wind bed.", "Noise", 0.7, 0.35, 0.7, 0, a=0.5, d=0.5, s=1.0, r=0.8)
P("Noise & Texture", "Pink Rumble", "low", "A low band of noise an octave down: a rumble.", "Noise", 0.2, 0.2, 0.3, -1, a=0.1, d=0.5, s=1.0, r=0.4)
P("Noise & Texture", "Particle Rain", "pattering", "Sparse particles with a wide spread: a patter of raindrops.", "Particle", 0.2, 0.7, 0.8, 2, d=0.5, s=1.0, r=0.3)
P("Noise & Texture", "Particle Swarm", "busy", "Dense particles with a narrow filter: a swarm of clicks.", "Particle", 0.8, 0.5, 0.2, 2, d=0.5, s=1.0, r=0.3)
P("Noise & Texture", "Dust Cloud", "dusty", "Sparse particles through a dark filter: scattered dust.", "Particle", 0.1, 0.25, 0.5, 1, d=0.5, s=1.0, r=0.4)
P("Noise & Texture", "Wave Terrain Texture", "evolving", "A wave-terrain path with a wide centre: a shifting, metallic texture.", "Wave Terrain", 0.8, 0.5, 0.8, 0, a=0.2, d=0.5, s=1.0, r=0.5)
P("Noise & Texture", "Grain Scatter", "granular", "Grains at low density: a scatter of formant blips.", "Grain", 0.8, 0.15, 0.3, 0, d=0.5, s=1.0, r=0.3)
P("Noise & Texture", "Swarm Hiss", "hissing", "A very large, widely detuned swarm: a hissing cloud of saws.", "Swarm", 1.0, 1.0, 0.1, 1, d=0.5, s=1.0, r=0.3)
P("Noise & Texture", "Metal Drone", "metallic", "Strong inharmonicity held at sustain: a metallic drone.", "Modal", 0.95, 0.4, 0.8, -1, a=0.1, d=0.5, s=1.0, r=0.8)
# ---- Arp & Rhythm ----
P("Arp & Rhythm", "Chip Arp Up", "retro", "The chiptune engine arpeggiating upward: an 8-bit run from held keys.", "Chiptune", 0.5, 0.2, 0.5, 0, d=0.03, s=0.0, r=0.03, arp=(8.0, 0))
P("Arp & Rhythm", "Pluck Arp", "bouncy", "A saw pluck arpeggiated up and down: bouncy eighths from held keys.", "VA VCF", 0.5, 0.55, 0.4, 0, d=0.03, s=0.0, r=0.03, arp=(7.0, 2))
P("Arp & Rhythm", "Acid Arp", "squelchy", "A resonant low-pass arpeggiated in 16ths: an acid pattern from held keys.", "VA VCF", 0.4, 0.45, 0.7, -1, d=0.025, s=0.0, r=0.025, arp=(10.0, 0))
P("Arp & Rhythm", "Bell Arp", "sparkling", "Modal bells arpeggiated downward: a falling shimmer.", "Modal", 0.5, 0.6, 0.4, 1, d=0.04, s=0.0, r=0.04, arp=(6.0, 1))
P("Arp & Rhythm", "FM Arp Random", "unpredictable", "FM keys arpeggiated at random: a generative, unpredictable line.", "FM", 0.5, 0.45, 0.2, 0, d=0.05, s=0.0, r=0.05, arp=(5.0, 3))
P("Arp & Rhythm", "Slow Pad Arp", "gentle", "A soft saw arpeggiated slowly up and down: a gentle, rolling pattern.", "VA VCF", 0.55, 0.4, 0.3, 0, a=0.0, d=0.15, s=0.0, r=0.15, arp=(2.0, 2))
P("Arp & Rhythm", "Fast Trance Arp", "driving", "A bright saw arpeggiated rapidly up: a driving trance run.", "Virtual Analog", 0.7, 0.6, 0.6, 0, d=0.02, s=0.0, r=0.02, arp=(14.0, 0))
P("Arp & Rhythm", "Marimba Arp", "woody", "Marimba bars arpeggiated up and down: a wooden, minimal pattern.", "Modal", 0.15, 0.25, 0.3, 0, d=0.15, s=0.0, r=0.2, arp=(8.0, 2))
P("Arp & Rhythm", "Bass Arp", "pulsing", "A low pulse arpeggiated downward: a pulsing bass motif.", "Virtual Analog", 0.3, 0.2, 0.2, -2, d=0.03, s=0.0, r=0.03, arp=(8.0, 1))
# ---- FM Patches ---- (filled by the exploration pass: see FM_PICKS)
import os
FM_PICKS = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "plaits_fm_picks.json")))
for e in FM_PICKS:
    P("FM Patches", e["name"], e["character"], e["purpose"], e["engine"], e["h"], e["t"], e["m"], e.get("o", 0), a=e.get("a", 0.0), d=e.get("d", 0.5), s=e.get("s", 1.0), r=e.get("r", 0.3))

order = [c for c in CATS if any(p["category"] == c for p in presets)]
init = {"Firmware": 0.0, "Engine": 8 / 23, "Detune": 0.5, "Pulse W/Sync": 0.5, "Tri->Saw": 0.5, "Attack": 0.0, "Decay": 0.5, "Sustain": 1.0, "Release": 0.3, "Colour": 0.5, "Octave": 0.5, "Arp": 0.0, "Output": 0.0}
doc = {"app": "plaits", "categories": order, "init": init, "first": ["Firmware", "Engine"], "presets": presets}
out = sys.argv[1] if len(sys.argv) > 1 else "assets/presets/plaits.json"
json.dump(doc, open(out, "w"), indent=1)
print(len(presets), "presets")
