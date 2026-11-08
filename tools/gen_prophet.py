#!/usr/bin/env python3
"""Writes assets/presets/prophet.json: the Prophet's factory bank.

Every preset is original, written from the parameter meanings in the app's own DSP (cutoff is semitones above the
keyboard-tracked base, envelope times follow seconds(x) = 0.001 * 20000^(x/127), LFO rate 0.022 Hz * (500/0.022)^(r/150)).
No Sequential factory content. Program Volume is set afterwards by the calibration test (cargo test calibrate_prophet --ignored).
"""
import json, sys

A = dict(
    f1='Osc 1 Frequency', f2='Osc 2 Frequency', t1='Osc 1 Fine', t2='Osc 2 Fine', s1='Osc 1 Shape', s2='Osc 2 Shape',
    w1='Osc 1 Shape Mod', w2='Osc 2 Shape Mod', g1='OSC1 Glide', g2='OSC2 Glide', mix='OSC Mix', sub='SubOct Level',
    noi='Noise Level', sync='Sync', gm='Glide Mode', gon='Glide on/off', bend='Pitch Bend Range', drift='OSC Drift',
    cut='Filter Cutoff', res='Filter Resonance', key='Filter Key Amount', aud='Filter Audio Mod', poles='Filter Poles',
    vca='VCA Level', spread='Pan Spread', fa='EnvF Amount', aa='EnvA Amount', fv='EnvF Velocity', av='EnvA Velocity',
    fdl='EnvF Delay', adl='EnvA Delay', fat='EnvF Attack', aat='EnvA Attack', fdc='EnvF Decay', adc='EnvA Decay',
    fsu='EnvF Sustain', asu='EnvA Sustain', frl='EnvF Release', arl='EnvA Release',
    e3d='Env3 Destination', e3a='Env3 Amount', e3at='Env3 Attack', e3dc='Env3 Decay', e3su='Env3 Sustain', e3rl='Env3 Release',
    e3rep='Env3 Repeat',
    l1r='LFO1 Rate', l2r='LFO2 Rate', l3r='LFO3 Rate', l4r='LFO4 Rate', l1s='LFO1 Shape', l2s='LFO2 Shape', l3s='LFO3 Shape',
    l4s='LFO4 Shape', l1a='LFO1 Amount', l2a='LFO2 Amount', l3a='LFO3 Amount', l4a='LFO4 Amount',
    l1d='LFO1 Destination', l2d='LFO2 Destination', l3d='LFO3 Destination', l4d='LFO4 Destination',
    l1k='LFO1 KeySync', l2k='LFO2 KeySync', l3k='LFO3 KeySync', l4k='LFO4 KeySync',
    mwa='Mod Wheel Amount', mwd='Mod Wheel Destination', pra='Pressure Mod Amount', prd='Pressure Mod Destination',
    vea='Velocity Mod Amount', ved='Velocity Mod Destination',
    fx='FX Select', fxon='FX on/off', fxmix='FX mix', fx1='FX Parameter 1', fx2='FX Parameter 2',
    keym='Key Mode', uni='Unison on/off', unim='Unison Mode', und='Unison Detune',
    bpm='BPM', div='Divide', arpm='Arp Mode', arpr='Arp Range', arprep='Arp Repeats', arp='Arp on/off', arpl='Arp Relatch on/off',
    layer='Layer Mode', split='Split Point', vol='Program Volume',
)
DEST = ["Off", "Osc 1 Freq", "Osc 2 Freq", "Osc All Freq", "Osc Mix", "Noise Level", "Sub Osc Level", "Osc 1 Shape", "Osc 2 Shape",
        "Osc All Shape", "Filter Cutoff", "Filter Resonance", "Filter Audio Mod", "VCA Level", "Pan Spread", "LFO 1 Freq", "LFO 2 Freq",
        "LFO 3 Freq", "LFO 4 Freq", "LFO All Freq", "LFO 1 Amount", "LFO 2 Amount", "LFO 3 Amount", "LFO 4 Amount", "LFO All Amount",
        "Filter Env Amount", "Amp Env Amount", "Env 3 Amount", "Env All Amount", "LPF Attack", "VCA Attack", "Env 3 Attack",
        "Env All Attack", "LPF Decay", "VCA Decay", "Env 3 Decay", "Env All Decay", "LPF Release", "VCA Release", "Env 3 Release",
        "Env All Release", "Mod 1 Amount", "Mod 2 Amount", "Mod 3 Amount", "Mod 4 Amount", "Mod 5 Amount", "Mod 6 Amount",
        "Mod 7 Amount", "Mod 8 Amount", "Osc Drift", "FX Mix", "FX Param 1", "FX Param 2"]
FX = {n: i for i, n in enumerate(["off", "mono", "stereo", "bbd", "chorus", "phaser_hi", "phaser_lo", "phaser_master", "flanger1",
                                  "flanger2", "reverb", "ring", "dist", "hp"])}
SH = dict(off=0, saw=1, sawtri=2, tri=3, pulse=4)
LFOSH = dict(tri=0, saw=1, rsaw=2, sq=3, rnd=4)
SRC = ["Off", "Seq 1", "Seq 2", "Seq 3", "Seq 4", "LFO 1", "LFO 2", "LFO 3", "LFO 4", "Env LPF", "Env VCA", "Env 3", "Pitch Bend",
       "Mod Wheel", "Pressure", "Breath", "Foot Pedal", "Expression Pedal", "Velocity", "Note Number", "Noise", "DC", "Audio Out"]
TIMEK = {'fat', 'fdc', 'frl', 'adc', 'arl', 'e3at', 'e3dc', 'e3rl'}
SIGNED = {'fa', 'e3a', 'mwa', 'pra', 'vea'}  # 127 = zero
# Notes the test plays for each category (MIDI numbers), held for 1.5 s.
PLAY = {}

presets, order = [], []


def P(cat, name, char, purpose, play=None, **kw):
    assert len(name) <= 24, name
    assert len(purpose) >= 12, name
    if cat not in order:
        order.append(cat)
    e = {}
    for k, v in kw.items():
        if k == 'abs':
            continue
        if k in ('cut', 'B_cut'):
            continue
        layer = ''
        if k.startswith('B_'):
            layer, k = 'B:', k[2:]
        if k in ('mod1', 'mod2', 'mod3', 'mod4'):  # (source, amount signed, destination)
            n = int(k[3])
            s, amt, d = v
            e[f'{layer}Mod{n} Source'] = SRC.index(s)
            e[f'{layer}Mod{n} Amount'] = 127 + amt
            e[f'{layer}Mod{n} Destination'] = DEST.index(d)
            continue
        if k in ('e3d', 'l1d', 'l2d', 'l3d', 'l4d', 'mwd', 'prd', 'ved'):
            v = DEST.index(v)
        elif k == 'fx':
            v = FX[v]
        elif k in ('s1', 's2'):
            v = SH[v]
        elif k in ('l1s', 'l2s', 'l3s', 'l4s'):
            v = LFOSH[v]
        elif k in SIGNED:
            v = 127 + v
        elif k in TIMEK and v != 0:
            # Written on a 0..100 'how long' scale; the engine's decay/release/filter-attack times follow
            # seconds(x) = 0.001 * 20000^(x/127), reaching -60 dB in that time.
            v = min(127, round(0.62 * v + 40))
        e[layer + A[k]] = int(v)
    # Cutoff is written as 'brightness at the keyboard': with full key tracking a value of c puts the filter
    # 2^((c-48)/12) times the note's frequency. 38 is added so that written 0..60 means dull..bright, and a
    # partly tracked filter is moved so that it sounds the same at the preset's first note.
    n0 = (play or [60])[0]
    if 'cut' in kw:
        if 'abs' in kw:
            c = kw['cut']
        else:
            c = kw['cut'] + 38 + (1 - kw.get('key', 64) / 64.0) * (n0 + 12)
        e['Filter Cutoff'] = max(0, min(164, round(c)))
    if 'B_cut' in kw:
        e['B:Filter Cutoff'] = max(0, min(164, round(kw['B_cut'] + 38)))
    if 'fx' in kw:
        e.setdefault('FX on/off', 1)
    if 'uni' in kw and kw['uni']:
        pass
    presets.append(dict(name=name, category=cat, character=char, purpose=purpose, edits=e, play=play or []))


# ------------------------------------------------------------------------------------------------ Bass
B = 'Bass'
P(B, 'Sub Anchor', 'round, pure', 'A pure low sine-like sub that carries the floor under a kick.', [36],
  f1=12, s1='tri', f2=12, s2='tri', mix=0, sub=60, cut=20, res=0, key=32, fa=10, fat=0, fdc=50, fsu=40, aat=0, adc=40, asu=127, arl=24, frl=24)
P(B, 'Saw Pressure', 'thick, driving', 'A two-saw bass with a filter punch for four-on-the-floor tracks.', [36],
  f1=12, s1='saw', f2=12, s2='saw', t2=57, mix=64, sub=50, cut=22, res=18, key=40, fa=40, fdc=58, fsu=20, arl=26, frl=30, poles=1)
P(B, 'Square Walker', 'hollow, woody', 'A hollow pulse bass for walking lines under a vocal.', [38],
  f1=12, s1='pulse', w1=50, f2=12, s2='pulse', w2=30, mix=64, cut=30, res=10, key=48, fa=30, fdc=52, fsu=30, adc=45, asu=90, arl=24)
P(B, 'Rubber Pluck Bass', 'snappy, elastic', 'A short plucky bass with a fast filter snap for funk grooves.', [40],
  f1=12, s1='saw', mix=0, sub=40, cut=10, res=35, key=64, fa=70, fdc=44, fsu=0, adc=48, asu=0, arl=22, frl=22)
P(B, 'Acid Line', 'squelchy, resonant', 'A resonant saw bass that squeals as the filter envelope bites.', [36],
  f1=12, s1='saw', mix=0, cut=0, res=100, key=24, fa=62, fdc=47, fsu=0, adc=50, asu=127, arl=25, frl=25, poles=1, gon=1, gm=1, g1=30)
P(B, 'Growl Bass', 'gritty, moving', 'A growling bass with a slow filter wobble for dubstep and halftime.', [36],
  f1=12, s1='saw', f2=12, s2='pulse', w2=25, mix=70, cut=28, res=55, key=20, fa=20, fdc=60, fsu=40,
  l1r=62, l1s='tri', l1a=70, l1d='Filter Cutoff', arl=30, fx='dist', fxmix=60, fx1=130, fx2=50)
P(B, 'Reese Stack', 'wide, phasing', 'Two detuned saws moving against each other: the drum-and-bass reese.', [34],
  f1=12, s1='saw', f2=12, s2='saw', t1=44, t2=57, mix=64, cut=26, res=15, key=36, fa=0, spread=70, aat=0, arl=30,
  l1r=48, l1s='tri', l1a=45, l1d='Osc 2 Freq', drift=30, fx='chorus', fxmix=45)
P(B, 'Fifth Bass', 'open, powerful', 'Root and a fifth above, thick enough for a rock-style track.', [36],
  f1=12, s1='saw', f2=19, s2='saw', mix=60, cut=30, res=10, key=40, fa=35, fdc=60, fsu=45, arl=28, poles=1)
P(B, 'Moog Style Thump', 'warm, fat', 'A warm four-pole bass with a soft attack, for soul and electro.', [36],
  f1=12, s1='sawtri', f2=12, s2='pulse', w2=50, mix=50, sub=55, cut=16, res=22, key=30, fa=48, fdc=55, fsu=25, arl=26, poles=1, aat=6)
P(B, 'Dirty Mono Lead Bass', 'raw, aggressive', 'A distorted bass with glide for 80s-style synth riffs.', [43],
  f1=12, s1='saw', f2=12, s2='saw', t2=60, mix=64, cut=34, res=30, key=30, fa=25, fdc=55, fsu=35, keym=2, gon=1, g1=22, gm=2,
  fx='dist', fxmix=50, fx1=100, fx2=60, arl=26)

# ------------------------------------------------------------------------------------------------ Lead
B = 'Lead'
LD = [72]
P(B, 'Solo Saw', 'bright, singing', 'A classic single saw lead that cuts through a band.', LD,
  f1=24, s1='saw', f2=24, s2='saw', t2=55, mix=64, cut=48, res=14, key=64, fa=18, fdc=60, fsu=70, asu=127, arl=34, keym=2, gon=1, g1=18, gm=2,
  l1r=62, l1s='tri', l1a=14, l1d='Osc All Freq', fx='stereo', fxmix=28, fx1=90, fx2=50)
P(B, 'Hollow Whistle', 'airy, pure', 'A soft triangle lead for slow melodies with space around them.', LD,
  f1=24, s1='tri', f2=36, s2='tri', mix=30, cut=60, res=0, key=64, fa=0, aat=14, arl=40, keym=2,
  l1r=68, l1s='tri', l1a=12, l1d='Osc All Freq', l1k=0, fx='reverb', fxmix=40, fx1=140, fx2=70)
P(B, 'Sync Scream', 'biting, cutting', 'A hard-synced lead whose pitch bend opens the sync sweep.', LD,
  f1=24, s1='saw', f2=36, s2='saw', sync=1, mix=100, cut=70, res=18, key=64, fa=20, fdc=60, fsu=80,
  mwa=60, mwd='Osc 2 Freq', keym=2, gon=1, g1=20, gm=2, arl=32, mod1=('Env LPF', 60, 'Osc 2 Freq'))
P(B, 'Unison Rave', 'huge, euphoric', 'A seven-voice unison saw for trance and rave breakdowns.', LD,
  f1=24, s1='saw', mix=0, cut=60, res=8, key=64, fa=12, uni=1, unim=6, und=8, spread=100, arl=36, asu=127,
  fx='reverb', fxmix=35, fx1=120, fx2=75)
P(B, 'Pulse Whistler', 'nasal, vocal', 'A narrow pulse lead with a vocal, formant-like filter.', LD,
  f1=24, s1='pulse', w1=18, f2=24, s2='pulse', w2=35, t2=53, mix=50, cut=44, res=40, key=64, fa=22, fdc=56, fsu=60, keym=2,
  l1r=65, l1a=10, l1d='Osc 1 Shape', arl=30)
P(B, 'Glide Solo', 'liquid, expressive', 'A mono lead with slow glide, made for expressive one-finger lines.', LD,
  f1=24, s1='sawtri', f2=24, s2='saw', t2=54, mix=50, cut=52, res=12, key=64, fa=14, fdc=64, fsu=90, keym=2, gon=1, g1=45, gm=2,
  l1r=60, l1a=16, l1d='Osc All Freq', fx='bbd', fxmix=30, fx1=110, fx2=50, arl=32, bend=2)
P(B, 'Octave Lead', 'strong, wide', 'The lead doubled an octave up: it is clear in dense mixes.', LD,
  f1=24, s1='saw', f2=36, s2='saw', mix=64, cut=58, res=10, key=64, fa=10, keym=2, arl=32, spread=40)
P(B, 'Digital Edge', 'glassy, metallic', 'A bright lead with ring modulation, like an FM lead.', LD,
  f1=24, s1='pulse', w1=50, f2=31, s2='sawtri', mix=60, cut=70, res=0, key=64, fa=0, keym=2, fx='ring', fxmix=34, fx1=150, fx2=60, arl=30)
P(B, 'Breath Lead', 'soft, human', 'A soft lead whose filter follows velocity, for dynamic playing.', LD,
  f1=24, s1='sawtri', f2=24, s2='tri', t2=54, mix=40, cut=40, res=5, key=64, fa=22, fv=100, fat=14, fdc=70, fsu=80, aat=10, keym=2,
  l1r=62, l1a=10, l1d='Filter Cutoff', arl=34)
P(B, 'Wide Chorus Lead', 'lush, 80s', 'A lead with chorus and stereo spread, for 80s ballads.', LD,
  f1=24, s1='saw', f2=24, s2='saw', t2=60, mix=64, cut=52, res=10, key=64, fa=12, keym=2, fx='chorus', fxmix=60, fx1=90, fx2=60, spread=90, arl=36)

# ------------------------------------------------------------------------------------------------ Pad
B = 'Pad'
CH = [60, 64, 67]
P(B, 'Slow Bloom', 'warm, evolving', 'A long-attack pad that blooms under a held chord.', CH,
  f1=24, s1='saw', f2=24, s2='saw', t2=57, mix=64, cut=30, res=8, key=48, fa=30, fat=60, fdc=70, fsu=60, aat=55, asu=127, arl=70, spread=100,
  fx='reverb', fxmix=35, fx1=140, fx2=80)
P(B, 'Glass Choir', 'airy, vocal', 'Soft pulses with breath, like a distant choir, for cinematic beds.', CH,
  f1=24, s1='pulse', w1=40, f2=36, s2='tri', mix=45, noi=6, cut=36, res=25, key=60, fa=10, aat=40, arl=60, spread=100,
  l1r=50, l1a=18, l1d='Osc 1 Shape', fx='reverb', fxmix=45, fx1=150, fx2=90)
P(B, 'Dark Matter', 'dark, heavy', 'A low, dark pad with slow filter motion for tension.', [48, 55, 60],
  f1=12, s1='saw', f2=24, s2='saw', t2=52, mix=50, cut=14, res=18, key=48, fa=25, fat=70, fdc=75, fsu=50, aat=50, arl=70, spread=80,
  l1r=35, l1s='tri', l1a=45, l1d='Filter Cutoff', poles=1, fx='reverb', fxmix=40, fx1=150, fx2=80)
P(B, 'Sweeping Cloud', 'moving, bright', 'A pad where the filter opens and closes slowly, like a tide.', CH,
  f1=24, s1='sawtri', f2=24, s2='saw', t2=56, mix=55, cut=38, res=30, key=56, fa=20, aat=35, arl=65, spread=90,
  l1r=32, l1s='tri', l1a=70, l1d='Filter Cutoff', fx='phaser_master', fxmix=35, fx1=100, fx2=50)
P(B, 'Pulse Width Pad', 'chorused, classic', 'Slowly moving pulse widths give a warm, ensemble-like pad.', CH,
  f1=24, s1='pulse', w1=50, f2=24, s2='pulse', w2=50, t2=53, mix=50, cut=42, res=6, key=58, fa=10, aat=30, arl=55, spread=100,
  l1r=40, l1a=60, l1d='Osc All Shape', fx='chorus', fxmix=40)
P(B, 'Frozen Lake', 'cold, still', 'A glassy, almost static pad for ambient intros.', CH,
  f1=24, s1='tri', f2=36, s2='sawtri', mix=40, cut=34, res=15, key=60, fa=0, aat=60, arl=80, spread=100, asu=127,
  fx='reverb', fxmix=60, fx1=160, fx2=100)
P(B, 'Analog Warmth', 'warm, simple', 'The all-purpose warm pad: two saws, slow attack, chorus.', CH,
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=36, res=6, key=56, fa=14, aat=34, arl=50, spread=80, fx='chorus', fxmix=45)
P(B, 'Choir Of Fifths', 'open, hollow', 'Roots and fifths in the pad itself, for ambiguous major or minor beds.', [48, 60],
  f1=24, s1='sawtri', f2=31, s2='sawtri', mix=50, cut=34, res=10, key=56, fa=8, aat=44, arl=60, spread=100, fx='reverb', fxmix=40, fx1=130, fx2=80)
P(B, 'Stacked Halo', 'big, layered', 'Two layers: a dark saw pad under a bright high shimmer.', CH,
  layer=1, f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=28, res=6, key=48, fa=10, aat=40, arl=60,
  B_f1=36, B_s1='tri', B_f2=48, B_s2='tri', B_mix=60, B_cut=60, B_aat=60, B_arl=70, B_asu=127, B_aa=127, B_key=64, B_vol=60, B_res=0, B_fa=0,
  spread=100, fx='reverb', fxmix=40, fx1=140, fx2=80)
P(B, 'Noise Pad', 'breathy, soft', 'Filtered noise under a tone, a soft breath you feel more than hear.', CH,
  f1=24, s1='tri', mix=0, noi=45, cut=30, res=35, key=60, fa=10, aat=45, arl=60, spread=100, fx='reverb', fxmix=40, fx1=140, fx2=80)

# ------------------------------------------------------------------------------------------------ Strings
B = 'Strings & Ensemble'
P(B, 'Tape Strings', 'warm, vintage', 'A classic string ensemble with a slow attack and chorus.', CH,
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=40, res=2, key=60, fa=6, aat=28, arl=44, spread=100, fx='chorus', fxmix=60, fx1=70, fx2=80)
P(B, 'Chamber Section', 'close, expressive', 'A smaller, tighter string sound for quiet arrangements.', CH,
  f1=24, s1='sawtri', f2=24, s2='saw', t2=56, mix=60, cut=34, res=4, key=60, fa=22, fv=80, aat=22, arl=36, spread=70, fx='reverb', fxmix=20, fx1=100, fx2=60)
P(B, 'Staccato Bows', 'short, rhythmic', 'Short string stabs for rhythmic arrangements and film chases.', CH,
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=36, res=5, key=60, fa=20, fdc=48, fsu=20, aat=8, adc=50, asu=40, arl=24, spread=80)
P(B, 'Solo Cello', 'rich, low', 'A low solo string with vibrato that settles in after the attack.', [48],
  f1=12, s1='saw', f2=12, s2='sawtri', t2=54, mix=50, cut=28, res=6, key=60, fa=18, fv=60, aat=26, arl=36, keym=2, l1r=62, l1a=16, l1d='Osc All Freq', l1k=1, fx='reverb', fxmix=22)
P(B, 'Violin Line', 'bright, singing', 'A high solo violin-like lead with delayed vibrato.', [72],
  f1=24, s1='saw', f2=24, s2='saw', t2=54, mix=50, cut=50, res=4, key=64, fa=16, fv=70, aat=20, arl=34, keym=2, l1r=65, l1a=18, l1d='Osc All Freq', fx='reverb', fxmix=24)
P(B, 'Wide Orchestra Bed', 'lush, cinematic', 'A huge stereo string bed for film cues.', [48, 55, 60, 64],
  f1=24, s1='saw', f2=24, s2='saw', t2=60, mix=64, cut=44, res=2, key=60, fa=10, aat=34, arl=56, spread=100, uni=1, unim=2, und=6,
  fx='chorus', fxmix=45, fx1=60, fx2=80)
P(B, 'Pizzicato', 'plucked, light', 'A bouncy pizzicato string for playful runs and arpeggios.', CH,
  f1=24, s1='pulse', w1=40, mix=0, cut=24, res=8, key=64, fa=45, fdc=44, fsu=0, aat=0, adc=44, asu=0, arl=28)
P(B, 'Synth Ensemble', 'electronic, glossy', 'The 80s synth ensemble: saw layer, phasing, wide.', CH,
  f1=24, s1='saw', f2=24, s2='pulse', w2=60, mix=50, t2=57, cut=44, res=5, key=60, fa=4, aat=24, arl=40, spread=100, fx='phaser_master', fxmix=40, fx1=60)

# ------------------------------------------------------------------------------------------------ Keys
B = 'Keys'
KY = [60, 64, 67]
P(B, 'Soft Electric Piano', 'warm, mellow', 'A mellow tine-like electric piano for chords and ballads.', KY,
  f1=24, s1='tri', f2=48, s2='sawtri', mix=14, cut=44, res=0, key=64, fa=18, fv=100, fdc=62, fsu=15, adc=64, asu=20, arl=40, aat=0, fx='chorus', fxmix=40)
P(B, 'Bright Tines', 'chimey, clear', 'A bright tine tone for lead lines and fills.', KY,
  f1=24, s1='sawtri', f2=60, s2='tri', mix=22, cut=56, res=0, key=64, fa=22, fv=110, fdc=58, fsu=10, adc=62, asu=15, arl=36)
P(B, 'Clav Funk', 'tight, funky', 'A plucky clavinet-like keyboard for funk rhythm parts.', KY,
  f1=24, s1='pulse', w1=18, mix=0, cut=36, res=20, key=64, fa=44, fv=90, fdc=44, fsu=5, adc=48, asu=0, arl=24)
P(B, 'Wurly Bark', 'woody, barking', 'A reedy electric piano that bites when you play hard.', KY,
  f1=24, s1='pulse', w1=40, f2=24, s2='tri', mix=40, cut=40, res=6, key=64, fa=28, fv=120, fdc=58, fsu=12, adc=62, asu=20, arl=34, fx='phaser_master', fxmix=24)
P(B, 'Dream Keys', 'dreamy, spacious', 'A soft keyboard with long reverb for slow, floaty chords.', KY,
  f1=24, s1='sawtri', f2=24, s2='tri', t2=54, mix=50, cut=44, res=0, key=64, fa=12, fv=60, fdc=66, fsu=20, adc=70, asu=30, arl=48,
  fx='reverb', fxmix=55, fx1=150, fx2=90)
P(B, 'Harpsichord', 'plucky, baroque', 'A bright dry harpsichord for baroque lines.', KY,
  f1=24, s1='pulse', w1=22, f2=36, s2='pulse', w2=30, mix=40, cut=50, res=4, key=64, fa=10, fdc=44, fsu=0, adc=48, asu=0, arl=20)
P(B, 'Glass Piano', 'cold, shiny', 'A cold glassy keyboard sound for modern pop.', KY,
  f1=24, s1='tri', f2=48, s2='pulse', w2=50, mix=30, cut=60, res=0, key=64, fa=10, fv=80, fdc=62, fsu=15, adc=64, asu=15, arl=40, fx='reverb', fxmix=30)
P(B, 'Rhodes Chorus', 'lush, silky', 'A rounded electric piano with deep chorus, a bedroom favourite.', KY,
  f1=24, s1='tri', f2=36, s2='sawtri', mix=20, cut=40, res=0, key=64, fa=14, fv=100, fdc=62, fsu=12, adc=64, asu=18, arl=40, fx='chorus', fxmix=70)
P(B, 'Spacey Stab Keys', 'stabby, wet', 'A short keyboard stab that rings out in an echo.', KY,
  f1=24, s1='saw', f2=24, s2='saw', t2=57, mix=64, cut=36, res=12, key=64, fa=36, fdc=48, fsu=0, adc=52, asu=0, arl=30, fx='stereo', fxmix=45, fx1=110, fx2=70)

# ------------------------------------------------------------------------------------------------ Brass & Winds
B = 'Brass & Winds'
P(B, 'Poly Brass', 'bold, classic', 'A bold brass section: the filter swells after the note starts.', KY,
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=26, res=8, key=64, fa=50, fat=18, fdc=56, fsu=60, aat=8, arl=34, spread=60, fx='chorus', fxmix=22)
P(B, 'Solo Trumpet', 'bright, brassy', 'A single trumpet-style line with a quick bright attack.', [67],
  f1=24, s1='saw', f2=24, s2='pulse', w2=55, mix=40, cut=34, res=8, key=64, fa=44, fat=10, fdc=54, fsu=60, aat=6, arl=30, keym=2,
  l1r=64, l1a=10, l1d='Osc All Freq', fx='reverb', fxmix=18)
P(B, 'Soft Horn', 'round, distant', 'A rounded horn, gentle enough for background harmony.', KY,
  f1=24, s1='sawtri', f2=24, s2='tri', mix=40, cut=24, res=4, key=64, fa=34, fat=22, fdc=60, fsu=60, aat=18, arl=40, spread=40, fx='reverb', fxmix=28)
P(B, 'Brass Stab', 'sharp, punchy', 'A short punchy brass stab for pop and funk hits.', KY,
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=22, res=5, key=64, fa=64, fat=4, fdc=46, fsu=25, aat=2, adc=52, asu=70, arl=26)
P(B, 'Flute Breath', 'airy, soft', 'A breathy flute-like lead with a touch of noise on the attack.', [76],
  f1=24, s1='tri', mix=0, noi=10, cut=54, res=8, key=64, fa=6, aat=12, arl=34, keym=2, l1r=65, l1a=12, l1d='Osc All Freq', fx='reverb', fxmix=24)
P(B, 'Reed Line', 'nasal, woody', 'A narrow pulse reed sound, close to an oboe or a clarinet.', [64],
  f1=24, s1='pulse', w1=22, f2=24, s2='pulse', w2=40, t2=53, mix=50, cut=40, res=14, key=64, fa=18, aat=10, arl=30, keym=2, l1r=62, l1a=12, l1d='Osc 1 Shape')
P(B, 'Synth Horns', 'wide, 80s', 'A big stacked horn hit for 80s pop hooks.', KY,
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=24, res=10, key=64, fa=58, fat=12, fdc=54, fsu=70, aat=6, arl=36, uni=1, unim=2, und=6, spread=80, fx='chorus', fxmix=30)
P(B, 'Sax Lead', 'raspy, expressive', 'A breathy, raspy saxophone-style lead with vibrato on mod wheel.', [67],
  f1=24, s1='saw', f2=24, s2='pulse', w2=45, mix=40, noi=6, cut=36, res=14, key=64, fa=34, fv=100, fat=8, fdc=56, fsu=60, aat=8, arl=34, keym=2,
  mwa=30, mwd='Osc All Freq', l1r=65, l1a=24, l1d='Osc All Freq')

# ------------------------------------------------------------------------------------------------ Pluck
B = 'Pluck'
P(B, 'Short Pluck', 'dry, tight', 'A dry, tight pluck: the starting point for pop melodies.', [72],
  f1=24, s1='saw', mix=0, cut=24, res=10, key=64, fa=60, fdc=46, fsu=0, adc=48, asu=0, arl=26)
P(B, 'Marimba Pluck', 'woody, round', 'A warm round pluck, close to a marimba.', [72],
  f1=24, s1='tri', f2=48, s2='tri', mix=20, cut=36, res=0, key=64, fa=20, fdc=48, fsu=0, adc=52, asu=0, arl=30)
P(B, 'Harp Strum', 'soft, clear', 'A soft plucked harp-style sound for arpeggio runs.', [72],
  f1=24, s1='tri', f2=24, s2='tri', t2=54, mix=40, cut=40, res=0, key=64, fa=16, fdc=56, fsu=0, adc=72, asu=0, arl=34, fx='reverb', fxmix=34)
P(B, 'Resonant Bleep', 'cute, electronic', 'A resonant bleep with a quick sweep: game-like melodies.', [72],
  f1=24, s1='pulse', w1=50, mix=0, cut=34, res=45, key=64, fa=50, fdc=44, fsu=0, adc=46, asu=0, arl=24)
P(B, 'Gated Saw Pluck', 'punchy, hard', 'A hard saw pluck with a longer sweep, for house stabs.', [60, 67],
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=20, res=18, key=64, fa=62, fdc=54, fsu=0, adc=54, asu=0, arl=28)
P(B, 'Kalimba', 'metallic, sweet', 'A thumb-piano-like pluck with a small ring-mod shimmer.', [72],
  f1=24, s1='tri', f2=45, s2='pulse', w2=50, mix=35, cut=44, res=0, key=64, fa=14, fdc=46, fsu=0, adc=52, asu=0, arl=30, fx='ring', fxmix=28, fx1=140, fx2=50)
P(B, 'Delay Pluck', 'echoing, rhythmic', 'A short pluck with a clear stereo delay: instant movement.', [72],
  f1=24, s1='saw', mix=0, cut=26, res=12, key=64, fa=56, fdc=48, fsu=0, adc=50, asu=0, arl=26, fx='stereo', fxmix=60, fx1=100, fx2=80)
P(B, 'Koto Pluck', 'twangy, bright', 'A bright narrow pluck with a snappy attack, close to a koto.', [72],
  f1=24, s1='pulse', w1=15, f2=24, s2='saw', t2=58, mix=30, cut=44, res=8, key=64, fa=30, fdc=44, fsu=0, adc=54, asu=0, arl=32)
P(B, 'Rubber Bass Pluck', 'elastic, low', 'An elastic low pluck for staccato basslines.', [48],
  f1=12, s1='saw', mix=0, cut=12, res=40, key=64, fa=66, fdc=42, fsu=0, adc=44, asu=0, arl=22, poles=1)

# ------------------------------------------------------------------------------------------------ Bells & Mallets
B = 'Bells & Mallets'
BE = [72]
P(B, 'Glass Bell', 'bright, shimmering', 'A bright ring-modulated bell that rings for seconds.', BE,
  f1=24, s1='tri', f2=43, s2='tri', mix=30, cut=70, res=0, key=64, fa=0, aat=0, adc=84, asu=0, arl=70, fx='ring', fxmix=40, fx1=130, fx2=60)
P(B, 'Church Bell', 'deep, inharmonic', 'A deep bell with an inharmonic second oscillator.', [60],
  f1=24, s1='tri', f2=41, s2='tri', t2=62, mix=50, cut=60, res=0, key=64, adc=90, asu=0, arl=80, fx='reverb', fxmix=40, fx1=140, fx2=90)
P(B, 'Vibraphone', 'soft, wobbly', 'A soft mallet tone with vibrato, the jazz vibes.', BE,
  f1=24, s1='tri', f2=48, s2='tri', mix=14, cut=60, res=0, key=64, adc=76, asu=0, arl=50, l1r=70, l1a=22, l1d='Amp Env Amount', fx='reverb', fxmix=26)
P(B, 'Glockenspiel', 'tiny, sparkly', 'A high, sparkly glockenspiel for toy-like melodies.', [84],
  f1=24, s1='tri', f2=48, s2='tri', mix=30, cut=80, res=0, key=64, adc=66, asu=0, arl=50)
P(B, 'Steel Pan', 'tropical, round', 'A tropical hollow note with a quick bloom and decay.', BE,
  f1=24, s1='pulse', w1=50, f2=36, s2='tri', mix=30, cut=40, res=14, key=64, fa=16, fdc=50, adc=62, asu=0, arl=40)
P(B, 'Music Box', 'delicate, nostalgic', 'A tiny music-box tone with a short ring.', [84],
  f1=24, s1='tri', f2=60, s2='tri', mix=18, cut=80, res=0, key=64, adc=62, asu=0, arl=44, fx='reverb', fxmix=24)
P(B, 'Gamelan Plate', 'metallic, soft', 'An inharmonic metal plate with a long decay.', BE,
  f1=24, s1='tri', f2=38, s2='tri', t2=60, mix=50, cut=50, res=0, key=64, adc=82, asu=0, arl=64, fx='reverb', fxmix=28)
P(B, 'Dark Chime', 'low, ominous', 'A low bell tone for horror and tension.', [48],
  f1=24, s1='tri', f2=39, s2='sawtri', mix=45, cut=30, res=0, key=64, adc=94, asu=0, arl=75, fx='reverb', fxmix=45, fx1=150, fx2=100)

# ------------------------------------------------------------------------------------------------ Arpeggios
B = 'Arpeggio'
AR = [60, 64, 67]


def arp(**kw):
    base = dict(arp=1, bpm=124, div=6, arpm=0, arpr=1)
    base.update(kw)
    return base


P(B, 'Rising Sixteenths', 'driving, bright', 'A classic upward saw arpeggio in sixteenth notes for pop and house.', AR,
  **arp(f1=24, s1='saw', mix=0, cut=24, res=10, key=64, fa=60, fdc=44, fsu=0, adc=48, asu=0, arl=26))
P(B, 'Falling Pulse', 'hollow, descending', 'A descending pulse arpeggio that sits behind a vocal.', AR,
  **arp(arpm=1, f1=24, s1='pulse', w1=40, mix=0, cut=22, res=12, key=64, fa=50, fdc=46, fsu=0, adc=50, asu=0, arl=28))
P(B, 'Up Down Glass', 'shimmering, steady', 'An up-and-down arpeggio with a glassy tone and long echo.', AR,
  **arp(arpm=2, f1=24, s1='tri', f2=48, s2='tri', mix=20, cut=60, res=0, key=64, adc=60, asu=0, arl=40, fx='stereo', fxmix=40, fx1=100, fx2=70))
P(B, 'Random Sparks', 'unpredictable, light', 'A random-order arpeggio that keeps a pattern from repeating.', AR,
  **arp(arpm=3, arpr=2, f1=24, s1='pulse', w1=30, mix=0, cut=30, res=15, key=64, fa=44, fdc=44, fsu=0, adc=46, asu=0, arl=24))
P(B, 'Trance Gate', 'pumping, wide', 'A fast eighth-note arpeggio with unison saws for trance.', AR,
  **arp(div=2, f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=36, res=10, key=64, fa=30, fdc=44, fsu=20, adc=46, asu=0, arl=24, spread=100))
P(B, 'Sunrise Run', 'warm, flowing', 'A slow soft arpeggio for ambient intros.', AR,
  **arp(bpm=84, div=6, arpr=2, f1=24, s1='sawtri', mix=0, cut=40, res=4, key=64, fa=18, fdc=58, fsu=0, adc=60, asu=0, arl=40, fx='reverb', fxmix=40, fx1=130, fx2=80))
P(B, 'Acid Arp', 'squelchy, nervous', 'A resonant arpeggio with a gliding bass voice, for acid.', AR,
  **arp(bpm=132, f1=12, s1='saw', mix=0, cut=5, res=95, key=30, fa=56, fdc=44, fsu=0, adc=46, asu=0, arl=24, poles=1))
P(B, 'Chord Pulse', 'rhythmic, plucky', 'Chord tones arpeggiated fast with pulse width movement.', AR,
  **arp(div=4, f1=24, s1='pulse', w1=50, f2=24, s2='pulse', w2=50, t2=54, mix=50, cut=34, res=10, key=64, fa=34, fdc=46, fsu=0, adc=48, asu=0, arl=26,
        l1r=60, l1a=40, l1d='Osc All Shape'))
P(B, 'Bell Arp', 'sparkling, light', 'A bell tone arpeggiated high, for chiming loops.', AR,
  **arp(arpr=2, f1=36, s1='tri', f2=60, s2='tri', mix=22, cut=70, res=0, key=64, adc=58, asu=0, arl=40, fx='reverb', fxmix=30))
P(B, 'Octave Bass Arp', 'low, bouncy', 'A low bass arpeggio in octaves for a rolling bass part.', [48, 55],
  **arp(arpr=1, f1=12, s1='saw', mix=0, sub=30, cut=14, res=18, key=64, fa=48, fdc=42, fsu=0, adc=44, asu=0, arl=24, poles=1))

# ------------------------------------------------------------------------------------------------ Texture & Drone
B = 'Texture & Drone'
P(B, 'Deep Space Drone', 'vast, low', 'A low drone for ambient and sound design that never settles.', [36],
  f1=12, s1='saw', f2=12, s2='saw', t2=53, mix=64, cut=18, res=22, key=40, fa=0, aat=40, arl=70, spread=100, drift=60,
  l1r=22, l1s='tri', l1a=40, l1d='Filter Cutoff', l2r=17, l2s='tri', l2a=60, l2d='Osc 2 Freq', fx='reverb', fxmix=50, fx1=150, fx2=100)
P(B, 'Wind Choir', 'breathy, cold', 'Filtered noise that sings in a resonant band: a wind choir.', CH,
  f1=24, s1='tri', mix=0, noi=70, cut=36, res=85, key=64, aat=36, arl=60, spread=100, l1r=30, l1a=50, l1d='Filter Cutoff', fx='reverb', fxmix=40)
P(B, 'Machine Hum', 'mechanical, steady', 'A low steady hum with slow beating, for factory and sci-fi beds.', [36],
  f1=12, s1='pulse', w1=50, f2=12, s2='pulse', w2=50, t2=54, mix=50, cut=14, res=40, key=20, aat=20, arl=40, spread=60, l1r=40, l1a=40, l1d='Osc All Shape')
P(B, 'Shimmer Fifths', 'bright, ethereal', 'A fifth-heavy drone with slow shimmer, a light ambient bed.', [48, 55],
  f1=24, s1='tri', f2=31, s2='tri', t2=54, mix=50, cut=60, res=0, key=64, aat=50, arl=70, spread=100, l1r=35, l1a=40, l1d='Osc 2 Freq', fx='reverb', fxmix=55, fx1=160, fx2=100)
P(B, 'Tide', 'rolling, soft', 'Noise and tone that swell slowly in and out, like waves.', CH,
  f1=24, s1='sawtri', mix=0, noi=36, cut=34, res=30, key=60, aat=34, arl=60, spread=100, l1r=22, l1s='tri', l1a=90, l1d='Amp Env Amount', fx='reverb', fxmix=40)
P(B, 'Vowel Morph', 'vocal, shifting', 'A pad with a resonant filter drifting through vowel-like peaks.', CH,
  f1=24, s1='saw', f2=24, s2='saw', t2=57, mix=64, cut=38, res=70, key=64, aat=30, arl=56, spread=80, l1r=40, l1s='tri', l1a=85, l1d='Filter Cutoff')
P(B, 'Breathing Metal', 'metallic, slow', 'Two detuned oscillators with ring modulation, gently breathing.', [48],
  f1=24, s1='pulse', w1=50, f2=29, s2='pulse', w2=50, mix=50, cut=44, res=20, key=64, aat=30, arl=60, l1r=28, l1a=60, l1d='Filter Cutoff', fx='ring', fxmix=30, fx1=140, fx2=60)
P(B, 'Dust Cloud', 'grainy, quiet', 'Quiet random-modulated noise for textures under a mix.', CH,
  f1=24, s1='tri', mix=0, noi=55, cut=40, res=20, key=64, aat=30, arl=50, spread=100, l1r=60, l1s='rnd', l1a=60, l1d='Filter Cutoff', fx='reverb', fxmix=35)

# ------------------------------------------------------------------------------------------------ FX & Noise
B = 'FX & Noise'
P(B, 'Riser', 'rising, tense', 'A noise sweep that climbs for several seconds: build-ups and transitions.', [60],
  f1=24, s1='saw', mix=0, noi=70, cut=70, abs=1, res=60, key=0, fa=100, fat=95, fdc=100, fsu=127, aat=60, asu=127, arl=36, spread=100, fx='reverb', fxmix=30)
P(B, 'Falling Laser', 'zappy, retro', 'A short pitch drop from high to low: lasers and game effects.', [72],
  f1=48, s1='pulse', w1=50, mix=0, cut=60, res=10, key=64, aat=0, adc=48, asu=0, arl=24, e3d='Osc All Freq', e3a=-100, e3dc=44, e3su=0, e3at=0)
P(B, 'Wind Gust', 'rushing, bright', 'Resonant noise with a slow open and close: a gust of wind.', [60],
  f1=24, s1='tri', mix=0, noi=100, cut=105, abs=1, res=70, key=0, fa=30, fat=60, fdc=75, fsu=30, aat=50, adc=75, asu=70, arl=50, spread=100)
P(B, 'Thunder Roll', 'low, rumbling', 'Dark noise with a slow decay: distant thunder.', [36],
  f1=12, s1='saw', mix=0, noi=100, cut=88, abs=1, res=25, key=0, fa=20, fdc=90, fsu=0, aat=0, adc=100, asu=0, arl=70, fx='reverb', fxmix=60, fx1=160, fx2=100)
P(B, 'Telephone Buzz', 'thin, harsh', 'A thin buzzing ring-mod tone: alarms and phones.', [72],
  f1=24, s1='pulse', w1=40, f2=36, s2='pulse', w2=20, mix=60, cut=70, res=10, key=64, fx='ring', fxmix=60, fx1=130, fx2=70, arl=24)
P(B, 'Alien Chatter', 'strange, fast', 'Random modulation of pitch and filter for alien-like chatter.', [72],
  f1=24, s1='pulse', w1=40, f2=24, s2='saw', mix=50, cut=50, res=45, key=64, l1r=105, l1s='rnd', l1a=40, l1d='Osc All Freq', l2r=95, l2s='rnd', l2a=60, l2d='Filter Cutoff', arl=26)
P(B, 'Engine Idle', 'low, rattling', 'A low pulse rattle, a motor ticking over.', [36],
  f1=0, s1='pulse', w1=25, f2=0, s2='pulse', w2=60, t2=60, mix=50, cut=36, res=20, key=24, aat=0, arl=24, l1r=95, l1s='sq', l1a=70, l1d='Amp Env Amount')
P(B, 'Sci Fi Sweep', 'swept, phasing', 'A phased sweep over a held tone, a sci-fi scanner.', [60],
  f1=24, s1='saw', f2=24, s2='saw', t2=58, mix=64, cut=0, res=50, key=30, fa=70, fat=70, fdc=84, fsu=50, aat=20, arl=44, fx='phaser_master', fxmix=60, fx1=90)

# ------------------------------------------------------------------------------------------------ Percussion
B = 'Percussion'
P(B, 'Analog Kick', 'deep, punchy', 'A deep kick drum from a sine-like pitch drop.', [36],
  f1=12, s1='tri', mix=0, cut=105, abs=1, res=0, key=0, aat=0, adc=48, asu=0, arl=24, e3d='Osc All Freq', e3a=60, e3dc=36, e3su=0, e3at=0)
P(B, 'Snare Snap', 'crisp, noisy', 'A noise-led snare with a short body.', [48],
  f1=24, s1='tri', mix=0, noi=100, cut=140, abs=1, res=0, key=0, fa=30, fdc=40, fsu=0, aat=0, adc=44, asu=0, arl=22, e3d='Osc All Freq', e3a=30, e3dc=28)
P(B, 'Closed Hat', 'tight, bright', 'A tight bright hi-hat made of high-passed noise.', [72],
  f1=24, s1='pulse', w1=50, f2=29, s2='pulse', w2=50, mix=50, noi=90, cut=160, abs=1, res=0, key=0, aat=0, adc=32, asu=0, arl=14, fx='hp', fxmix=127, fx1=200)
P(B, 'Open Hat', 'long, shimmering', 'A longer hi-hat tail for off-beat accents.', [72],
  f1=24, s1='pulse', w1=50, f2=29, s2='pulse', w2=50, mix=50, noi=100, cut=160, abs=1, res=0, key=0, aat=0, adc=75, asu=0, arl=50, fx='hp', fxmix=127, fx1=200)
P(B, 'Tom Drop', 'round, falling', 'A round tom with a pitch drop; it plays across the keyboard.', [48],
  f1=12, s1='tri', mix=0, cut=70, key=64, aat=0, adc=52, asu=0, arl=26, e3d='Osc All Freq', e3a=40, e3dc=38)
P(B, 'Clap Burst', 'bursting, noisy', 'A noise burst with a stuttering envelope: a hand clap.', [60],
  f1=24, s1='pulse', mix=0, noi=100, cut=135, abs=1, res=18, key=0, aat=0, adc=48, asu=0, arl=26, l1r=100, l1s='sq', l1a=80, l1d='Amp Env Amount')
P(B, 'Rim Click', 'dry, woody', 'A short dry click for rhythmic accents.', [72],
  f1=24, s1='pulse', w1=50, f2=48, s2='tri', mix=40, noi=30, cut=150, abs=1, res=10, key=0, aat=0, adc=28, asu=0, arl=14)
P(B, 'Metal Cowbell', 'hard, ringing', 'Two pulse tones a fifth apart, a classic cowbell.', [60],
  f1=24, s1='pulse', w1=50, f2=31, s2='pulse', w2=50, mix=50, cut=60, res=10, key=64, aat=0, adc=56, asu=0, arl=26)

# ------------------------------------------------------------------------------------------------ Organ
B = 'Organ'
P(B, 'Drawbar Organ', 'full, steady', 'A full drawbar-style organ for gospel and rock chords.', KY,
  f1=24, s1='pulse', w1=50, f2=36, s2='pulse', w2=50, mix=50, sub=70, cut=80, res=0, key=64, aat=0, arl=18, asu=127, fx='chorus', fxmix=40)
P(B, 'Percussive Organ', 'clicky, bright', 'An organ with a bright key click for rhythm playing.', KY,
  f1=24, s1='pulse', w1=50, f2=48, s2='pulse', w2=50, mix=40, sub=40, cut=70, res=0, key=64, fa=20, fdc=36, fsu=0, aat=0, arl=18, asu=127)
P(B, 'Vibrato Organ', 'wobbly, retro', 'A soft organ with fast vibrato, the 60s combo organ.', KY,
  f1=24, s1='pulse', w1=40, f2=36, s2='pulse', w2=40, mix=50, cut=70, res=0, key=64, aat=0, arl=20, asu=127, l1r=82, l1a=24, l1d='Osc All Freq')
P(B, 'Pipe Organ', 'wide, solemn', 'A pipe-organ-like stack of octaves for church music.', KY,
  f1=12, s1='tri', f2=36, s2='pulse', w2=50, mix=50, sub=60, cut=70, res=0, key=64, aat=14, arl=30, asu=127, fx='reverb', fxmix=50, fx1=150, fx2=100)
P(B, 'Reed Organ', 'nasal, wheezy', 'A reedy harmonium-like organ with a nasal tone.', KY,
  f1=24, s1='pulse', w1=20, f2=24, s2='saw', t2=52, mix=40, cut=40, res=12, key=64, aat=20, arl=24, asu=127)
P(B, 'Rotary Wash', 'swirling, big', 'An organ with a fast phaser for a swirling rotary effect.', KY,
  f1=24, s1='pulse', w1=50, f2=36, s2='pulse', w2=50, mix=50, sub=50, cut=70, res=0, key=64, aat=0, arl=20, asu=127, fx='phaser_master', fxmix=70, fx1=130)

# Keep the Program Volume the calibration test measured, when the file already has one.
import os
dest = sys.argv[1] if len(sys.argv) > 1 else 'prophet.json'
if os.path.exists(dest):
    old = {p['name']: p['edits'].get('Program Volume') for p in json.load(open(dest))['presets']}
    for p in presets:
        if old.get(p['name']) is not None and 'Program Volume' not in p['edits']:
            p['edits']['Program Volume'] = old[p['name']]
out = dict(app='prophet', categories=order, presets=presets)
json.dump(out, open(sys.argv[1] if len(sys.argv) > 1 else 'prophet.json', 'w'), indent=1)
from collections import Counter
c = Counter(p['category'] for p in presets)
print(len(presets), dict(c))
names = [p['name'] for p in presets]
assert len(set(names)) == len(names)
