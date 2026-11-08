#!/usr/bin/env python3
"""Writes assets/presets/elements.json.  Run: python3 tools/gen_elements.py assets/presets/elements.json

Each preset is a designed starting point for the Elements voice, written in the module's own terms (the panel in order:
exciters, then the resonator).  Keys: c contour, bo bow, bt bow timbre, bl blow, fl flow, bk blow timbre, st strike,
ma mallet, sk strike timbre, g geometry, br brightness, d damping, p position, sp space (0..2, 1.75+ freezes the reverb),
m model (Modal/String/Strings/Ominous), o octave (-3..3), fm (semitones).  Anything not named stays at the panel default.
"""
import json, sys

DEFAULT = dict(c=1.0, bo=0.0, bt=0.5, bl=0.0, fl=0.5, bk=0.5, st=0.8, ma=0.5, sk=0.5, g=0.2, br=0.5, d=0.25, p=0.3, sp=0.5, m="Modal", o=0, fm=0)
MODELS = ["Modal", "String", "Strings", "Ominous"]
LABEL = dict(c="Contour", bo="Bow", bt="Bow Timbre", bl="Blow", fl="Flow", bk="Blow Timbre", st="Strike", ma="Mallet", sk="Strike Timbre",
             g="Geometry", br="Brightness", d="Damping", p="Position", sp="Space", m="Model", o="Octave", fm="FM")


def norm(k, v):
    if k == "sp":
        return v / 2.0
    if k == "o":
        return (v + 3) / 6.0
    if k == "fm":
        return (v + 12) / 24.0
    if k == "m":
        return MODELS.index(v) / 3.0
    return v


def values(d):
    full = dict(DEFAULT)
    full.update(d)
    # `d` below is written as how strongly the body is damped (high = short ring).  The panel's Damping control is measured to
    # work the other way round (high = longer ring), so it is flipped here; DEFAULT's 0.25 is the panel's own value.
    out = {}
    for k, v in full.items():
        if k == "d" and "d" in d:
            v = 1.0 - v
        out[LABEL[k]] = round(norm(k, v), 6)
    return out


P = []


def add(cat, name, char, purpose, **kw):
    P.append((cat, name, char, purpose, kw))


# ---------------------------------------------------------------- Wood & Bars
C = "Wood & Bars"
add(C, "Rosewood Bar", "warm", "A mallet on a rosewood bar: round, short, with a soft attack for melodies.", g=0.12, br=0.38, d=0.5, ma=0.25, sk=0.35, p=0.35, sp=0.3)
add(C, "Marimba Low", "woody", "A low marimba note with a long hollow thump for bass lines in a mallet ensemble.", g=0.1, br=0.3, d=0.38, ma=0.2, sk=0.3, p=0.5, o=-1, sp=0.35)
add(C, "Vibes Bar", "mellow", "A struck metal-bar tone with a long soft ring, in the vibraphone register.", g=0.3, br=0.45, d=0.15, ma=0.3, sk=0.4, p=0.45, sp=0.5)
add(C, "Hard Mallet Block", "dry", "A hard mallet on a dense bar: a short, bright click with almost no ring.", g=0.18, br=0.7, d=0.72, ma=0.7, sk=0.8, p=0.25, sp=0.15)
add(C, "Kalimba Tine", "plinky", "A thin, high plucked tine: quick bright attack and a short wooden tail.", g=0.25, br=0.55, d=0.45, ma=0.45, sk=0.6, p=0.2, o=1, sp=0.4)
add(C, "Log Drum", "hollow", "A tuned hollow log: a rounded knock with a deep body and short tail.", g=0.08, br=0.25, d=0.62, ma=0.15, sk=0.25, p=0.6, o=-1, sp=0.25)
add(C, "Xylophone Tip", "bright", "A hard, dry, high xylophone bar for fast staccato figures.", g=0.14, br=0.8, d=0.7, ma=0.6, sk=0.85, p=0.15, o=1, sp=0.2)
add(C, "Boomwhacker", "tubular", "A hollow plastic tube struck on the end: a pure pitched thud with short ring.", g=0.05, br=0.2, d=0.55, ma=0.35, sk=0.3, p=0.05, sp=0.2)
add(C, "Steel Pan Mid", "ringing", "A tenor-pan style tone: a soft strike and a bright, singing, medium-length ring.", g=0.4, br=0.6, d=0.28, ma=0.4, sk=0.5, p=0.4, sp=0.55)
add(C, "Temple Block", "clacky", "A pitched wooden block with a very short tail, used for rhythmic ticks.", g=0.2, br=0.45, d=0.85, ma=0.55, sk=0.6, p=0.3, o=0, sp=0.1)
add(C, "Slit Drum Deep", "boomy", "A large slit drum an octave down: slow bloom of low wood resonance.", g=0.06, br=0.18, d=0.3, ma=0.1, sk=0.2, p=0.55, o=-2, sp=0.4)

# ---------------------------------------------------------------- Bells & Gongs
C = "Bells & Gongs"
add(C, "Temple Bell", "deep", "A large temple bell: dark strike, slow decay and a rich inharmonic halo.", g=0.78, br=0.62, d=0.1, ma=0.35, sk=0.45, p=0.3, o=-1, sp=0.85)
add(C, "Church Bell", "solemn", "A cast bell with a strong hum and prime: a stately toll with a long decay.", g=0.68, br=0.58, d=0.08, ma=0.3, sk=0.4, p=0.25, o=-1, sp=0.9)
add(C, "Sleigh Bell", "jingle", "Small bright bells: a sharp strike, a short shimmer and almost no body.", g=0.88, br=0.92, d=0.32, ma=0.7, sk=0.9, p=0.12, o=2, sp=0.35)
add(C, "Tam-Tam", "crashing", "A big gong: a soft mallet blooms into a wash of inharmonic partials.", g=0.95, br=0.7, d=0.15, ma=0.2, sk=0.3, p=0.5, o=-1, sp=1.0)
add(C, "Tubular Bell", "orchestral", "A long chime tube: a clear pitch with a ringing, slowly dying overtone cloud.", g=0.55, br=0.68, d=0.12, ma=0.4, sk=0.55, p=0.2, sp=0.7)
add(C, "Bell Tree", "sparkle", "A high cluster of tiny bells for accents and transitions.", g=0.82, br=0.88, d=0.22, ma=0.6, sk=0.8, p=0.1, o=2, sp=0.6)
add(C, "Singing Bowl", "meditative", "A struck bowl whose inharmonic partials slowly beat against each other.", g=0.5, br=0.42, d=0.04, ma=0.15, sk=0.3, p=0.7, sp=0.6)
add(C, "Handbell Choir", "pure", "A clean handbell: a quick clear strike with a smooth, even decay.", g=0.45, br=0.55, d=0.14, ma=0.35, sk=0.5, p=0.35, o=1, sp=0.45)
add(C, "Gamelan Gong Ageng", "ceremonial", "A deep gong note under a gamelan ensemble: a low swell with a long ring.", g=0.85, br=0.35, d=0.05, ma=0.1, sk=0.2, p=0.6, o=-2, sp=0.9)
add(C, "Anvil", "industrial", "A struck anvil: a hard hit and a metallic ring with a medium tail.", g=0.72, br=0.5, d=0.3, ma=0.85, sk=0.7, p=0.45, o=-1, sp=0.2)
add(C, "Cathedral Toll", "epic", "A distant bell in a huge room: a soft strike drowned in a long reverb.", g=0.6, br=0.38, d=0.12, ma=0.12, sk=0.25, p=0.3, o=-1, sp=1.5)

# ---------------------------------------------------------------- Glass & Crystal
C = "Glass & Crystal"
add(C, "Wine Glass", "pure", "A tapped wine glass: a thin, clear pitch that rings for a long time.", g=0.48, br=0.85, d=0.22, ma=0.3, sk=0.7, p=0.15, o=1, sp=0.55)
add(C, "Crystal Ping", "icy", "A short bright tap on crystal: very high partials and a quick fade.", g=0.62, br=0.85, d=0.3, ma=0.3, sk=0.75, p=0.3, o=0, sp=0.45)
add(C, "Ice Chimes", "cold", "A shower of thin glassy tones for sparkling accents.", g=0.72, br=0.9, d=0.2, ma=0.8, sk=0.85, p=0.1, o=2, sp=0.8)
add(C, "Glass Harp Touch", "ethereal", "A struck glass with a long, slow decay and a faint beating shimmer.", g=0.36, br=0.78, d=0.2, ma=0.2, sk=0.5, p=0.2, o=1, sp=0.9)
add(C, "Test Tube", "clinical", "A small tube tapped hard: a clean tone and thin body that rings briefly.", g=0.28, br=0.82, d=0.3, ma=0.65, sk=0.8, p=0.1, o=1, sp=0.25)
add(C, "Music Box Comb", "nostalgic", "A tiny steel comb: a gentle pluck with a bright, delicate ring.", g=0.3, br=0.75, d=0.33, ma=0.45, sk=0.65, p=0.12, o=2, sp=0.4)
add(C, "Dew Drops", "delicate", "Single clear tones with a soft attack and long reverb, as falling droplets.", g=0.42, br=0.7, d=0.26, ma=0.15, sk=0.4, p=0.3, o=1, sp=1.1)
add(C, "Frozen Lake", "vast", "A crystalline strike that dissolves into a wide, cold space.", g=0.58, br=0.8, d=0.18, ma=0.25, sk=0.55, p=0.25, o=1, sp=1.4)

# ---------------------------------------------------------------- Plucked Strings
C = "Plucked Strings"
add(C, "Nylon Guitar", "warm", "A nylon string plucked near the soundhole: round, with a medium decay.", m="String", g=0.2, br=0.4, d=0.3, ma=0.3, sk=0.4, p=0.4, sp=0.25)
add(C, "Steel Guitar", "bright", "A steel string plucked near the bridge: bright, with a fast spiky attack.", m="String", g=0.3, br=0.55, d=0.3, ma=0.4, sk=0.45, p=0.4, sp=0.25)
add(C, "Harp Pluck", "flowing", "A harp string plucked with the finger: soft attack and a long, clean decay.", m="String", g=0.22, br=0.5, d=0.15, ma=0.25, sk=0.35, p=0.3, o=1, sp=0.45)
add(C, "Koto String", "pointed", "A tight, bright pluck with a sharp pick attack and a ringing tail.", m="String", g=0.4, br=0.72, d=0.2, ma=0.6, sk=0.75, p=0.08, sp=0.3)
add(C, "Banjo", "twangy", "A short, bright, trebly pluck with a quick fade and a metallic edge.", m="String", g=0.45, br=0.85, d=0.55, ma=0.7, sk=0.85, p=0.06, sp=0.1)
add(C, "Muted Pluck", "tight", "A palm-muted string: a dull thud with the body damped quickly.", m="String", g=0.15, br=0.3, d=0.8, ma=0.35, sk=0.35, p=0.35, sp=0.15)
add(C, "Upright Bass String", "round", "A fat string an octave down: thick body, slow bloom and a rounded decay.", m="String", g=0.18, br=0.35, d=0.28, ma=0.2, sk=0.35, p=0.45, o=-1, sp=0.2)
add(C, "Harpsichord Jack", "baroque", "A quill plucking a short string: a sharp click and a bright, brief ring.", m="String", g=0.35, br=0.8, d=0.5, ma=0.65, sk=0.85, p=0.07, sp=0.2)
add(C, "Sitar Drone Pluck", "buzzy", "A string with a dense, buzzing spectrum and a long metallic sustain.", m="String", g=0.78, br=0.78, d=0.12, ma=0.5, sk=0.6, p=0.1, sp=0.35)
add(C, "Mandolin Tremolo Hit", "bright", "A bright, high pluck for tremolo playing with a quick, tight fade.", m="String", g=0.25, br=0.6, d=0.3, ma=0.55, sk=0.5, p=0.4, o=1, sp=0.2)
add(C, "Zither Bloom", "shimmering", "A string with a lot of reverb on a gentle pluck: a wide, soft bloom.", m="String", g=0.28, br=0.55, d=0.2, ma=0.3, sk=0.45, p=0.25, o=1, sp=1.1)
add(C, "Dulcimer Hammer", "gentle", "A soft-hammered string with a woody attack and a medium decay.", m="String", g=0.18, br=0.52, d=0.22, ma=0.35, sk=0.5, p=0.28, sp=0.4)

# ---------------------------------------------------------------- Sympathetic Strings
C = "Sympathetic Strings"
add(C, "Sitar Sympathetics", "resonant", "A struck string that sets a bank of sympathetic strings ringing.", m="Strings", g=0.3, br=0.6, d=0.18, ma=0.5, sk=0.6, p=0.2, sp=0.4)
add(C, "Hardanger Fiddle", "folk", "A bowed melody string over a haze of ringing understrings.", m="Strings", c=1.0, st=0.0, bo=0.55, bt=0.6, g=0.35, br=0.55, d=0.22, p=0.3, sp=0.35)
add(C, "Harp of Glass", "crystal", "A bright struck cluster of strings with a long, even, glassy decay.", m="Strings", g=0.15, br=0.82, d=0.08, ma=0.3, sk=0.55, p=0.25, o=1, sp=0.6)
add(C, "Piano Soundboard", "wooden", "A dull strike on a bank of strings: a soft thud and a body of low resonance.", m="Strings", g=0.25, br=0.4, d=0.28, ma=0.2, sk=0.3, p=0.5, o=-1, sp=0.3)
add(C, "Autoharp Wash", "lush", "A wide, soft strum-like wash with long reverb and sympathetic shimmer.", m="Strings", g=0.45, br=0.58, d=0.12, ma=0.4, sk=0.45, p=0.35, sp=1.0)
add(C, "Drone Strings", "droning", "Strings that keep ringing: a very long decay with a sustained bowed note.", m="Strings", st=0.5, bo=0.35, bt=0.45, g=0.5, br=0.45, d=0.04, ma=0.3, p=0.4, sp=0.7)
add(C, "Moon Strings", "dreamy", "A distant, soft strike into long reverb with slow sympathetic bloom.", m="Strings", g=0.55, br=0.42, d=0.08, ma=0.15, sk=0.3, p=0.6, o=-1, sp=1.3)
add(C, "Rain Harp", "glittering", "Bright strings with a fast, glittery attack and a medium decay.", m="Strings", g=0.62, br=0.9, d=0.3, ma=0.7, sk=0.85, p=0.1, o=1, sp=0.55)
add(C, "String Piano Pluck", "hammered", "A hard strike that excites a bank of resonant strings with a hammered edge.", m="Strings", g=0.12, br=0.62, d=0.35, ma=0.8, sk=0.75, p=0.15, sp=0.25)

# ---------------------------------------------------------------- Bowed
C = "Bowed"
add(C, "Cello Bow", "warm", "A slow bowed string an octave down: a rounded, throaty sustain.", m="String", st=0.0, bo=0.65, bt=0.55, g=0.15, br=0.4, d=0.35, p=0.4, o=-1, sp=0.4)
add(C, "Violin Bow", "singing", "A medium bow on a bright string with a steady, expressive sustain.", m="String", st=0.0, bo=0.6, bt=0.5, g=0.2, br=0.65, d=0.3, p=0.3, o=1, sp=0.4)
add(C, "Glass Bowed", "eerie", "A bowed crystal tone: pure, sustained, with a slow quiver.", m="Modal", st=0.0, bo=0.5, bt=0.45, g=0.5, br=0.82, d=0.12, p=0.2, o=1, sp=0.6)
add(C, "Bowed Gong", "cinematic", "A bowed metal plate: a slow build into a dense, rich, swelling noise-like tone.", m="Modal", st=0.0, bo=0.6, bt=0.6, g=0.9, br=0.6, d=0.1, p=0.5, o=-1, sp=0.8)
add(C, "Cymbal Bow", "shimmer", "A cymbal edge bowed: a high, airy sheen that grows while the note is held.", m="Modal", st=0.0, bo=0.5, bt=0.7, g=0.95, br=0.85, d=0.16, p=0.1, o=0, sp=0.7)
add(C, "Soft Bow Pad", "mellow", "A gentle bow with a warm, slow-moving tone that works as a pad.", m="String", st=0.0, bo=0.4, bt=0.3, g=0.18, br=0.35, d=0.1, p=0.45, sp=0.8)
add(C, "Scratch Bow", "gritty", "A pressured bow with a coarse, scratchy tone and a lot of friction noise.", m="String", st=0.0, bo=0.85, bt=0.9, g=0.25, br=0.6, d=0.5, p=0.15, sp=0.25)
add(C, "Bowed Bar Marimba", "hollow", "A bowed wooden bar: a smooth, woody, sustaining tone.", m="Modal", st=0.0, bo=0.45, bt=0.4, g=0.15, br=0.35, d=0.3, p=0.4, sp=0.4)
add(C, "Bowed Tines", "plaintive", "A bowed tine with a thin, high, sustained voice and a bit of wobble.", m="Modal", st=0.0, bo=0.5, bt=0.55, g=0.3, br=0.7, d=0.2, p=0.25, o=1, sp=0.5)
add(C, "Double Bass Bow", "growly", "A heavy slow bow two octaves down: a deep, gritty, growling sustain.", m="String", st=0.0, bo=0.75, bt=0.65, g=0.2, br=0.3, d=0.45, p=0.5, o=-2, sp=0.25)
add(C, "Bowed Strings Bank", "swelling", "A bowed string that wakes the sympathetic bank: a slow-rising rich chord-like tone.", m="Strings", st=0.0, bo=0.55, bt=0.5, g=0.4, br=0.5, d=0.1, p=0.35, sp=0.65)
add(C, "Bowed Chimes", "mystic", "A bowed set of bars with a long sustain and gentle beating between overtones.", m="Modal", st=0.0, bo=0.4, bt=0.45, g=0.6, br=0.65, d=0.1, p=0.3, sp=0.9)

# ---------------------------------------------------------------- Breath & Flute
C = "Breath & Flute"
add(C, "Pan Flute", "breathy", "A tube blown across the top: a soft pitched tone with an airy edge.", m="Modal", st=0.0, bl=0.6, fl=0.45, bk=0.4, g=0.08, br=0.45, d=0.4, p=0.3, sp=0.5)
add(C, "Bamboo Flute", "woody", "A blown bamboo tube with a warm tone and a little breath noise.", m="Modal", st=0.0, bl=0.35, fl=0.45, bk=0.5, g=0.12, br=0.45, d=0.45, p=0.4, o=1, sp=0.45)
add(C, "Ocarina", "round", "A smooth, rounded, pitched blow with very little noise.", m="Modal", st=0.0, bl=0.5, fl=0.3, bk=0.3, g=0.05, br=0.3, d=0.45, p=0.4, sp=0.3)
add(C, "Shakuhachi Breath", "windy", "A strongly blown tube with a wide, noisy attack and a dark, airy body.", m="Modal", st=0.0, bl=0.6, fl=0.5, bk=0.65, g=0.1, br=0.4, d=0.4, p=0.2, o=0, sp=0.5)
add(C, "Wind In Pipes", "hollow", "A wind through long pipes with a whistle-like pitch and a lot of air.", m="String", st=0.0, bl=0.75, fl=0.8, bk=0.7, g=0.2, br=0.5, d=0.5, p=0.25, sp=0.55)
add(C, "Whistle Tone", "thin", "A narrow, high, pure whistle with a hint of breath.", m="Modal", st=0.0, bl=0.4, fl=0.2, bk=0.8, g=0.05, br=0.75, d=0.25, p=0.1, o=2, sp=0.3)
add(C, "Bottle Blow", "hollow", "A blown bottle neck: a deep hoot with a slow, airy rise.", m="Modal", st=0.0, bl=0.6, fl=0.55, bk=0.3, g=0.04, br=0.2, d=0.55, p=0.5, o=-1, sp=0.35)
add(C, "Glass Whisper", "ghostly", "A faint breath across glass: mostly air, with a thin pitched ring inside.", m="Modal", st=0.0, bl=0.45, fl=0.85, bk=0.85, g=0.5, br=0.85, d=0.35, p=0.2, o=1, sp=0.8)
add(C, "Ney Reed", "reedy", "A rough, nasal blown tone with a strong buzz from the string model.", m="String", st=0.0, bl=0.7, fl=0.35, bk=0.55, g=0.45, br=0.6, d=0.35, p=0.15, sp=0.4)
add(C, "Wind Cave", "spacious", "A distant breath in a large resonant space: slow, dark, wide.", m="Strings", st=0.0, bl=0.55, fl=0.6, bk=0.35, g=0.35, br=0.35, d=0.15, p=0.45, o=-1, sp=1.2)

# ---------------------------------------------------------------- Drums & Percussion
C = "Drums & Percussion"
add(C, "Tom Low", "boomy", "A low tuned tom: a firm hit and a short, deep thump.", m="Modal", g=0.02, br=0.22, d=0.6, ma=0.35, sk=0.4, p=0.5, o=-2, sp=0.15)
add(C, "Tom High", "punchy", "A higher tom with a fast, bright attack and a short, tight decay.", m="Modal", g=0.05, br=0.5, d=0.5, ma=0.4, sk=0.5, p=0.4, o=0, sp=0.15)
add(C, "Conga Slap", "bright", "A hand-struck skin: a sharp slap and a quick hollow ring.", m="Modal", g=0.12, br=0.6, d=0.65, ma=0.75, sk=0.8, p=0.1, o=-1, sp=0.1)
add(C, "Kick Resonant", "deep", "A very low, short resonant thud for a soft kick or body hit.", m="Modal", g=0.0, br=0.12, d=0.7, ma=0.2, sk=0.2, p=0.6, o=-3, sp=0.1)
add(C, "Taiko Boom", "huge", "A big drum with a long deep boom and a slow dark ring.", m="Modal", g=0.06, br=0.2, d=0.42, ma=0.3, sk=0.3, p=0.55, o=-3, sp=0.5)
add(C, "Frame Drum", "earthy", "A medium hand drum with a rounded hit and a short, soft ring.", m="Modal", g=0.1, br=0.35, d=0.68, ma=0.45, sk=0.45, p=0.45, o=-1, sp=0.2)
add(C, "Tabla Bayan", "gliding", "A low hand drum with a rounded, bouncy attack and a short bloom.", m="Modal", g=0.1, br=0.3, d=0.55, ma=0.3, sk=0.35, p=0.55, o=-2, fm=-2, sp=0.15)
add(C, "Metal Hit", "clangy", "A short struck sheet metal: bright, inharmonic and quickly damped.", m="Modal", g=0.8, br=0.7, d=0.8, ma=0.8, sk=0.85, p=0.3, o=0, sp=0.1)
add("Drums & Percussion", "Cowbell", "metal", "A short, clanking metal pitch with a dry, bright strike.", g=0.62, br=0.6, d=0.58, ma=0.75, sk=0.8, p=0.4, sp=0.1)
add(C, "Rim Click", "clicky", "A very short, bright, high click for accents.", m="Modal", g=0.18, br=0.8, d=0.92, ma=0.7, sk=0.9, p=0.1, o=1, sp=0.05)
add(C, "Wood Drum Hit", "dry", "A dry wooden drum: a firm hit and a short boxy tail.", m="Modal", g=0.1, br=0.4, d=0.8, ma=0.5, sk=0.55, p=0.35, o=-1, sp=0.1)

# ---------------------------------------------------------------- Bass
C = "Bass"
add(C, "Resonant Sub Bar", "deep", "A low struck bar: a rounded sub with a medium, even decay.", m="Modal", g=0.02, br=0.15, d=0.4, ma=0.2, sk=0.2, p=0.6, o=-2, sp=0.15)
add(C, "String Bass Pluck", "round", "A plucked low string with a warm, woody sustain.", m="String", g=0.12, br=0.3, d=0.3, ma=0.25, sk=0.3, p=0.5, o=-2, sp=0.15)
add(C, "Metal Bass", "clangy", "A low struck plate with an inharmonic, harsh edge on the attack.", m="Modal", g=0.7, br=0.35, d=0.4, ma=0.6, sk=0.55, p=0.4, o=-2, sp=0.2)
add(C, "Bowed Sub", "growling", "A long, slow bowed bass with a deep growl.", m="String", st=0.0, bo=0.7, bt=0.7, g=0.15, br=0.25, d=0.4, p=0.5, o=-2, sp=0.2)
add(C, "Marimba Bass", "woody", "A hollow wood bass with a quick bounce and a short low ring.", m="Modal", g=0.08, br=0.22, d=0.45, ma=0.2, sk=0.3, p=0.55, o=-2, sp=0.2)
add(C, "Pulse Pluck Bass", "tight", "A short, tight, low pluck for fast bass sequences.", m="String", g=0.1, br=0.28, d=0.3, ma=0.35, sk=0.4, p=0.45, o=-2, sp=0.1)
add(C, "Gong Sub", "ominous", "A deep struck metal with a slow, heavy swell and long ring.", m="Modal", g=0.35, br=0.1, d=0.15, ma=0.1, sk=0.2, p=0.6, o=-3, sp=0.5)
add(C, "Strings Bass Bloom", "thick", "A low strike on sympathetic strings: a fat, bloom-like bass with a long fade.", m="Strings", g=0.25, br=0.22, d=0.15, ma=0.2, sk=0.25, p=0.5, o=-2, sp=0.3)
add(C, "Blown Bass Tube", "hooting", "A low tube blown softly: a hollow, steady, round bass tone.", m="Modal", st=0.0, bl=0.55, fl=0.4, bk=0.25, g=0.03, br=0.18, d=0.4, p=0.5, o=-2, sp=0.2)

# ---------------------------------------------------------------- Drones
C = "Drones"
add(C, "Tanpura Bed", "meditative", "A sustained drone of ringing strings: a long, even, resonant bed.", m="Strings", st=0.2, bo=0.6, bt=0.4, g=0.35, br=0.5, d=0.1, ma=0.3, p=0.3, sp=0.8)
add(C, "Didgeridoo", "tribal", "A low pulsing hum with a nasal, buzzing growl from the bowed string.", m="String", st=0.0, bo=0.6, bt=0.85, bl=0.3, fl=0.2, g=0.5, br=0.35, d=0.35, p=0.2, o=-2, sp=0.2)
add(C, "Breath Drone", "airy", "A low sustained breath over resonant strings: a soft, steady hum.", m="Strings", st=0.0, bl=0.5, fl=0.6, bk=0.4, bo=0.25, g=0.4, br=0.4, d=0.1, p=0.35, o=-1, sp=0.8)
add(C, "Industrial Hum", "mechanical", "A machine hum from a bowed metal plate with a gritty edge.", m="Modal", st=0.0, bo=0.55, bt=0.8, g=0.85, br=0.5, d=0.2, p=0.4, o=-2, sp=0.3)
add(C, "Strings Fifth Bed", "warm", "A slow bow on sympathetic strings an octave down: a wide, warm, steady bed.", m="Strings", st=0.4, bo=0.5, bt=0.5, g=0.45, br=0.45, d=0.08, ma=0.3, p=0.3, o=-1, sp=0.7)
add(C, "Pipe Organ Hum", "church", "A steady blown tone on a resonant string bank: a soft, organ-like hum.", m="Strings", st=0.0, bl=0.7, fl=0.3, bk=0.3, g=0.3, br=0.55, d=0.15, p=0.4, o=-1, sp=0.6)
add(C, "Bowed Bowl Drone", "meditative", "A bowed singing bowl held low: a slow, rich, metallic hum.", m="Modal", st=0.0, bo=0.5, bt=0.4, g=0.55, br=0.4, d=0.08, p=0.5, o=-1, sp=0.8)
add(C, "Stone Wind", "barren", "A low wind across a rough, dense body: a steady, dark, rushing tone.", m="Modal", st=0.0, bl=0.8, fl=0.85, bk=0.3, g=0.8, br=0.3, d=0.2, p=0.3, o=-1, sp=0.6)
add(C, "Low Reed Drone", "buzzy", "A blown and bowed low string: a thick, reedy, droning hum.", m="String", st=0.0, bl=0.6, fl=0.4, bk=0.55, bo=0.3, g=0.4, br=0.5, d=0.3, p=0.4, o=-2, sp=0.3)

# ---------------------------------------------------------------- Space & Textures
C = "Space & Textures"
add(C, "Bell In A Hall", "suspended", "A bell strike given a very long reverb: the body rings out into a large room.", m="Modal", g=0.7, br=0.6, d=0.1, ma=0.3, sk=0.45, p=0.3, sp=1.6)
add(C, "Glass In A Cave", "icy", "A glass tap in a cold, wide reverb that carries the ring far beyond the note.", m="Modal", g=0.55, br=0.85, d=0.18, ma=0.25, sk=0.5, p=0.2, o=1, sp=1.65)
add(C, "Harp In A Cistern", "stasis", "A plucked string whose reverb tail holds the note long after the string has faded.", m="String", g=0.3, br=0.5, d=0.15, ma=0.3, sk=0.4, p=0.3, sp=1.6)
add(C, "Gong In A Hangar", "huge", "A gong strike in a vast reverb: a dark, spreading wash that lingers.", m="Modal", g=0.9, br=0.55, d=0.06, ma=0.2, sk=0.3, p=0.5, o=-1, sp=1.7)
add(C, "Breath In Fog", "ghostly", "A breath of air smeared into a soft noise bed by a very long reverb.", m="Modal", st=0.2, bl=0.3, fl=0.6, bk=0.5, g=0.4, br=0.7, d=0.2, p=0.3, sp=1.7)
add(C, "Resonant Noise Wash", "hissing", "A noisy breath on a bright body that turns into a slow, airy wash.", m="Strings", st=0.0, bl=0.8, fl=1.0, bk=0.9, g=0.7, br=0.9, d=0.3, p=0.1, o=1, sp=1.0)
add(C, "Soft Cluster", "diffuse", "A soft strike on a dense body, smeared by reverb into a cloud.", m="Strings", g=0.6, br=0.45, d=0.12, ma=0.2, sk=0.3, p=0.5, sp=1.5)

# ---------------------------------------------------------------- Rattles & Particles
C = "Rattles & Particles"
add(C, "Wind Chime Wood", "airy", "A stream of small wooden taps while the key is held: bamboo chimes in a breeze.", g=0.35, br=0.65, d=0.4, ma=0.9, sk=0.7, p=0.1, o=1, sp=0.75)
add(C, "Snare Rattle", "noisy", "A held rattle of particles on a tight body: a snare-like buzz while the key is down.", m="Modal", g=0.08, br=0.72, d=0.75, ma=0.95, sk=0.8, p=0.2, o=0, sp=0.15)
add(C, "Shaker Hold", "rattling", "A continuous stream of particle hits while the key is held, like a shaken shaker.", m="Modal", g=0.9, br=0.8, d=0.5, ma=0.95, sk=0.95, p=0.05, o=1, sp=0.15)
add(C, "Particle Rain", "granular", "A stream of mallet particles through a long reverb: soft crackle in a wide room.", m="Modal", g=0.85, br=0.85, d=0.45, ma=0.95, sk=0.9, p=0.1, o=1, sp=0.9)
add(C, "Dust And Wood", "crackling", "A steady dusting of tiny mallet hits on a damped wood body while the key is held.", m="Modal", g=0.12, br=0.55, d=0.7, ma=0.95, sk=0.75, p=0.3, sp=0.4)
add(C, "Rain Stick Wood", "pattering", "A wooden tube filled with seeds: a soft pour of taps on a hollow body while the key is held.", m="Modal", g=0.3, br=0.6, d=0.5, ma=0.95, sk=0.6, p=0.4, o=0, sp=0.5)
add(C, "Seed Pod Rattle", "dry", "A dry pod rattle on a string body: a light, busy stream of tiny clicks while held.", m="String", g=0.4, br=0.7, d=0.85, ma=0.95, sk=0.8, p=0.2, o=1, sp=0.1)
add(C, "Hail On Metal", "harsh", "A dense stream of hard hits on a metal plate: a bright, harsh patter while held.", m="Modal", g=0.85, br=0.9, d=0.6, ma=0.95, sk=1.0, p=0.1, o=0, sp=0.3)
add(C, "Gravel Pour", "coarse", "A low, coarse stream of stones on a deep body: a rumbling pour while the key is down.", m="Modal", g=0.5, br=0.35, d=0.6, ma=0.95, sk=0.5, p=0.5, o=-2, sp=0.4)

# Dropped: the breath exciter's level is not repeatable (the same preset peaked anywhere from 0.2 to 0.97 on different renders).
DROP = ['Shakuhachi Breath', 'Wind In Pipes', 'Whistle Tone', 'Resonant Noise Wash', 'Pan Flute', 'Bamboo Flute', 'Ocarina', 'Pipe Organ Hum', 'Stone Wind', 'Blown Bass Tube', 'Bottle Blow', 'Metal Hit', 'Anvil', 'Bowed Gong', 'Breath In Fog', 'Wind Cave', 'Rain Stick Wood', 'Double Bass Bow']
P = [(('Drums & Percussion' if x[1] == 'Anvil' else x[0]),) + tuple(x[1:]) for x in P if x[1] not in DROP]

cats = []
cats = []
for c, *_ in P:
    if c not in cats:
        cats.append(c)
names = [p[1] for p in P]
assert len(set(n.lower() for n in names)) == len(names), "duplicate names"
assert all(len(n) <= 24 for n in names), [n for n in names if len(n) > 24]
init = values({})
doc = {
    "app": "elements",
    "categories": cats,
    "init": init,
    "presets": [dict(name=n, category=c, character=ch, purpose=pu, values=values(kw)) for c, n, ch, pu, kw in P],
}
json.dump(doc, open(sys.argv[1], "w"), indent=2, sort_keys=True)
print(len(P), "presets in", len(cats), "categories")
