#!/usr/bin/env python3
"""Adds the style banks to assets/presets/june_60.json: 100 presets derived from the 12 originals.

The 12 originals stay exactly as they are (tests compare them with the app's old patch table). Each new preset copies
one original and overrides some controls (D below); the purpose line says "in the spirit of", and nothing here is, or
claims to be, anyone's actual patch. Level is set afterwards by the calibration test
(cargo test calibrate_june60 -- --ignored), which keeps whatever Level a preset already has.
Usage: python3 tools/gen_june60.py assets/presets/june_60.json
"""
import json, sys, copy

path = sys.argv[1] if len(sys.argv) > 1 else 'assets/presets/june_60.json'
doc = json.load(open(path))
ORIG = 12
orig = doc['presets'][:ORIG]
old_levels = {p['name']: p['values'].get('Level') for p in doc['presets'][ORIG:]}
BASE = {p['name']: p for p in orig}
CH = dict(off=0.0, one=1 / 3, two=2 / 3, both=1.0)
presets = [copy.deepcopy(p) for p in orig]
cats = list(doc['categories'][:8])


def D(base, cat, name, char, purpose, **over):
    assert len(name) <= 24 and purpose.endswith('.') and len(purpose) >= 24, name
    v = dict(BASE[base]['values'])
    for k, x in over.items():
        k = k.replace('_', ' ')
        assert k in v or k == 'Level', k
        v[k] = x
    if old_levels.get(name) is not None:
        v['Level'] = old_levels[name]
    if cat not in cats:
        cats.append(cat)
    presets.append(dict(category=cat, character=char, name=name, purpose=purpose, values=v))


# ---- Berlin School
B = 'Berlin School'
D('Pluck', B, 'Sequencer Pulse', 'tight, steady', 'A short pulse pluck for sequenced lines, in the spirit of 70s Berlin-school electronic music.', Cutoff=0.26, Resonance=0.4, Env_Amount=0.62, Decay=0.28, Pulse=0.9, Saw=0.1, PWM=0.3, Chorus=0.0)
D('Warm Pad', B, 'Rotor Pad', 'slow, turning', 'A dark pad whose filter turns slowly, in the spirit of long 70s analog soundscapes.', Attack=0.8, Release=0.85, Cutoff=0.36, LFO_Filter=0.55, LFO_Rate=0.1, Sub=0.4, Chorus=CH['two'])
D('Sub Bass', B, 'Long Wave', 'low, endless', 'A very low sustained drone with a slow swell, in the spirit of 70s ambient electronics.', Attack=0.9, Release=0.8, Sustain=1.0, Sub=0.9, Saw=0.5, Cutoff=0.3, Env_Amount=0.1, Chorus=CH['one'], Resonance=0.12)
D('Strings', B, 'Cathedral Strings', 'huge, soft', 'Slow strings with a wide chorus and moving pulse width, in the spirit of 70s string-machine music.', Attack=0.7, Release=0.8, PWM=0.6, LFO_Rate=0.14, Chorus=CH['both'], Cutoff=0.55)
D('Wind', B, 'Moor Choir', 'breathy, vocal', 'A choir-like pad with breath and a slow vocal filter, in the spirit of 70s electronic choirs.', Noise=0.22, Pulse=0.6, Saw=0.2, Attack=0.65, Release=0.8, LFO_Filter=0.4, LFO_Rate=0.17, Resonance=0.5, Cutoff=0.45)
D('Fat Lead', B, 'Cassette Lead', 'warm, wobbling', 'A warm lead with slow glide and tape-like vibrato, in the spirit of 70s analog solos.', Portamento=0.5, LFO_Pitch=0.25, LFO_Rate=0.55, LFO_Delay=0.6, Cutoff=0.5, Chorus=CH['one'], Sub=0.1)
D('Fat Lead', B, 'Mono Pilgrim', 'singing, unison', 'A unison lead that glides slowly from note to note, in the spirit of 70s Berlin-school melodies.', Voices=1.0, Portamento=0.65, Saw=1.0, Sub=0.0, Cutoff=0.42, Resonance=0.2, LFO_Pitch=0.1, Range=0.5)
D('Sub Bass', B, 'Throb Bass', 'pulsing, low', 'A low bass whose filter throbs slowly, in the spirit of 70s analog sequencer grooves.', LFO_Filter=0.6, LFO_Rate=0.4, Cutoff=0.32, Resonance=0.35, Sustain=0.8, Decay=0.55)
D('Sweep', B, 'Orbit Sweep', 'rising, bright', 'A long resonant filter sweep that peaks and falls away, in the spirit of 70s analog build-ups.', Attack=0.8, Release=0.8, Env_Amount=0.9, Resonance=0.7, Cutoff=0.14, Saw=0.9, Pulse=0.2, Sustain=0.4)
D('Warm Pad', B, 'Hollow Horizon', 'hollow, wide', 'A hollow pulse pad with moving width, in the spirit of 70s electronic ambience.', Pulse=0.9, Saw=0.0, PW_Mode=1.0, PWM=0.55, LFO_Rate=0.12, Sub=0.0, Cutoff=0.6, Attack=0.55)
D('Organ', B, 'Mist Organ', 'soft, steady', 'A soft organ-like chord tone with a long release, in the spirit of 70s analog keyboards.', Cutoff=0.6, Sub=0.5, Pulse=0.8, Release=0.55, Chorus=CH['two'], VCA=0.0, Attack=0.12)
D('E-Piano', B, 'Wire Rain', 'bright, plinking', 'A bright plinking tone that rings and fades, in the spirit of early electronic sequences.', Cutoff=0.45, Resonance=0.3, Env_Amount=0.5, Decay=0.4, Sustain=0.0, Release=0.5, Pulse=0.6, Saw=0.2, HPF=CH['two'])
D('Wind', B, 'Reactor Hum', 'low, buzzing', 'A low hum of noise and sub oscillator with slow movement, in the spirit of 70s electronic drones.', Noise=0.4, Sub=0.8, Saw=0.3, Range=0.0, Cutoff=0.28, Attack=0.3, LFO_Filter=0.3, LFO_Rate=0.08, Resonance=0.45)
D('Pluck', B, 'Tape Flute', 'airy, reedy', 'A thin pulse with a breath of noise, a flute-like tone in the spirit of 70s tape keyboards.', Pulse=0.7, Saw=0.0, PWM=0.15, Noise=0.1, Cutoff=0.5, Attack=0.1, Decay=0.5, Sustain=0.5, Release=0.35, LFO_Pitch=0.12, LFO_Delay=0.4, Range=1.0)
D('Wind', B, 'Polar Wind', 'cold, hissing', 'A cold wind with slow filter motion, in the spirit of 70s electronic atmospheres.', Noise=1.0, Cutoff=0.34, Resonance=0.65, LFO_Filter=0.5, LFO_Rate=0.14, Attack=0.7, Release=0.8, Chorus=CH['off'], HPF=CH['two'])
D('Brass', B, 'Slow Brass Dawn', 'noble, rising', 'A brass-like swell that opens slowly, in the spirit of 70s synthesizer fanfares.', Attack=0.5, Env_Amount=0.7, Cutoff=0.3, Release=0.4, Sustain=0.75, Chorus=CH['one'], Saw=0.9, Pulse=0.5)
D('Warm Pad', B, 'Pulse Tide', 'swaying, warm', 'A warm pad whose pulse width sways like a tide, in the spirit of 70s analog string pads.', PW_Mode=1.0, PWM=0.7, LFO_Rate=0.2, Pulse=0.7, Saw=0.5, Attack=0.6, Release=0.7, Cutoff=0.48, Sub=0.2)

# ---- Synth-pop & New Wave
B = 'Synth-pop & New Wave'
D('Pluck', B, 'Polaroid Hook', 'bright, bouncy', 'A bright pulse pluck for sequenced hooks, in the spirit of early-80s synth-pop.', Range=1.0, Pulse=0.95, Saw=0.2, Cutoff=0.45, Resonance=0.15, Decay=0.26, Chorus=CH['one'], PWM=0.4)
D('Sub Bass', B, 'Cold Factory', 'mechanical, hard', 'A hard monophonic bass with a metallic edge, in the spirit of early-80s electronic pop.', Voices=1.0, Saw=0.8, Sub=0.5, Cutoff=0.3, Resonance=0.45, Env_Amount=0.5, Decay=0.3, Sustain=0.3, Range=0.0, Chorus=CH['off'])
D('Sub Bass', B, 'Dancefloor Bass', 'punchy, round', 'A punchy round bass for four-to-the-bar pop, in the spirit of 80s dance-pop.', Saw=0.6, Pulse=0.3, Sub=0.7, Cutoff=0.28, Env_Amount=0.6, Decay=0.32, Sustain=0.1, Release=0.12, Resonance=0.28, Chorus=CH['off'], Range=0.0)
D('Brass', B, 'Neon Brass', 'glossy, wide', 'A glossy stacked brass stab, in the spirit of 80s synth-pop hooks.', Attack=0.05, Env_Amount=0.5, Cutoff=0.4, Decay=0.4, Sustain=0.55, Release=0.2, Chorus=CH['two'], Pulse=0.6, Saw=0.9)
D('Fat Lead', B, 'Glass Hook', 'sharp, singing', 'A bright lead for the hook, in the spirit of 80s synth-pop melodies.', Voices=0.0, Cutoff=0.65, Resonance=0.25, Pulse=0.5, Saw=0.7, Sub=0.0, Chorus=CH['two'], Portamento=0.08, LFO_Pitch=0.18, Range=1.0)
D('Strings', B, 'Violet Section', 'glossy, wide', 'A glossy chorused ensemble, in the spirit of 80s ballad synths.', Attack=0.3, Release=0.45, Chorus=CH['both'], Cutoff=0.7, PWM=0.4, Saw=0.9, Pulse=0.5, HPF=CH['two'])
D('Warm Pad', B, 'Robot Choir', 'hollow, vocal', 'A hollow choir-like pad with a touch of breath, in the spirit of early electronic-pop vocoder textures.', Noise=0.12, Pulse=0.85, Saw=0.0, Cutoff=0.42, Resonance=0.55, PW_Mode=1.0, PWM=0.5, LFO_Rate=0.3, Attack=0.25, Release=0.4)
D('Pluck', B, 'Metro Marimba', 'woody, sequenced', 'A wooden sequenced pluck for rhythmic riffs, in the spirit of 80s new-wave synths.', Pulse=0.55, Saw=0.0, Sub=0.2, Cutoff=0.38, Resonance=0.3, Decay=0.36, Env_Amount=0.5, Range=0.5, Chorus=CH['off'])
D('E-Piano', B, 'Chrome Clav', 'tight, metallic', 'A tight metallic keyboard stab, in the spirit of 80s new-wave funk.', Pulse=0.9, PWM=0.15, Cutoff=0.5, Resonance=0.35, Env_Amount=0.55, Decay=0.28, Sustain=0.0, Release=0.18, HPF=CH['both'], Chorus=CH['off'])
D('E-Piano', B, 'Wire Bell', 'tiny, cold', 'A cold little bell-like tone for counter-melodies, in the spirit of early synth-pop.', Range=1.0, Pulse=0.5, Saw=0.0, Sub=0.0, Cutoff=0.7, Decay=0.55, Sustain=0.0, Release=0.6, Resonance=0.1, HPF=CH['two'], Chorus=CH['one'])
D('Fat Lead', B, 'Detune Hook', 'wide, sweet', 'A wide chorused lead with a gentle glide, in the spirit of 80s synth-pop singles.', Chorus=CH['both'], Portamento=0.25, Voices=0.0, Cutoff=0.58, Saw=0.9, Pulse=0.3, LFO_Pitch=0.12, Release=0.3)
D('Sub Bass', B, 'Round Pop Bass', 'round, bouncy', 'A round bouncy bass for pop grooves, in the spirit of early-80s synth-pop.', Saw=0.2, Pulse=0.5, Sub=0.8, Cutoff=0.36, Env_Amount=0.4, Decay=0.42, Sustain=0.3, Resonance=0.12, Range=0.5, Chorus=CH['off'], Release=0.2)
D('Organ', B, 'Combo Dream', 'cheesy, bright', 'A bright combo-organ-like tone with fast vibrato, in the spirit of new-wave keyboards.', Cutoff=0.82, Pulse=0.9, Sub=0.3, LFO_Pitch=0.3, LFO_Rate=0.7, LFO_Delay=0.2, Chorus=CH['one'], Range=1.0, Release=0.15)
D('Pluck', B, 'Press Start', 'playful, bleepy', 'A quick resonant bleep for sequencer riffs, in the spirit of early video-game-flavoured pop.', Range=1.0, Pulse=0.7, Saw=0.0, Resonance=0.65, Cutoff=0.22, Env_Amount=0.8, Decay=0.18, Sustain=0.0, Release=0.1, PWM=0.3, Chorus=CH['off'])
D('Warm Pad', B, 'Square Dream', 'hollow, sweet', 'A hollow pulse-width pad with a slow shimmer, in the spirit of early-80s synth ensembles.', Pulse=0.8, Saw=0.3, PW_Mode=1.0, PWM=0.5, LFO_Rate=0.25, Cutoff=0.5, Chorus=CH['two'], Attack=0.4, Release=0.5)
D('Strings', B, 'Sad Machine', 'wistful, soft', 'A soft, slightly sad pad for chorus lines, in the spirit of 80s synth-pop ballads.', Cutoff=0.4, Saw=0.9, Pulse=0.2, Chorus=CH['both'], LFO_Pitch=0.08, LFO_Rate=0.4, LFO_Delay=0.7, Attack=0.45, Release=0.55)
D('Brass', B, 'Pop Stab', 'short, bright', 'A short bright stab for pop chords, in the spirit of 80s dance-pop.', Attack=0.0, Decay=0.28, Sustain=0.0, Release=0.15, Env_Amount=0.55, Cutoff=0.45, Chorus=CH['one'], Resonance=0.1)

# ---- Film & Cinematic
B = 'Film & Cinematic'
D('Brass', B, 'Brass Rising', 'noble, broad', 'A broad brass swell that opens slowly, in the spirit of epic synth film themes.', Attack=0.55, Env_Amount=0.75, Cutoff=0.28, Sustain=0.8, Release=0.5, Chorus=CH['two'], Resonance=0.12)
D('Brass', B, 'Fanfare Hit', 'bold, heroic', 'A big short brass hit for trailers and fanfares, in the spirit of cinematic synth scores.', Attack=0.02, Decay=0.35, Sustain=0.4, Release=0.3, Env_Amount=0.6, Cutoff=0.4, Saw=1.0, Pulse=0.6, Sub=0.3, Chorus=CH['both'], Range=0.5)
D('Warm Pad', B, 'Rain Glass', 'airy, wet', 'A glassy airy pad for slow rainy scenes, in the spirit of cinematic synth scores.', Pulse=0.7, Saw=0.2, Noise=0.06, Attack=0.55, Release=0.8, Cutoff=0.62, Resonance=0.2, Chorus=CH['both'], HPF=CH['one'], Range=1.0)
D('Sub Bass', B, 'Pulse Cue', 'low, throbbing', 'A low steady pulse bass for tense scenes, in the spirit of modern cinematic scores.', Sub=0.9, Saw=0.3, Cutoff=0.24, Resonance=0.4, Decay=0.3, Sustain=0.5, Release=0.15, LFO_Filter=0.35, LFO_Rate=0.55, Chorus=CH['off'])
D('Brass', B, 'Mourning Horn', 'distant, sad', 'A rounded horn tone with slow vibrato for lonely melodies, in the spirit of cinematic synth music.', Attack=0.3, Pulse=0.3, Saw=0.8, Cutoff=0.34, Env_Amount=0.2, Release=0.45, LFO_Pitch=0.18, LFO_Rate=0.5, LFO_Delay=0.6, Chorus=CH['one'])
D('Strings', B, 'Lament Section', 'rich, aching', 'A low string section with slow vibrato for an aching melody, in the spirit of cinematic scores.', Range=0.0, Attack=0.45, Release=0.6, Cutoff=0.42, LFO_Pitch=0.14, LFO_Rate=0.45, LFO_Delay=0.7, Chorus=CH['two'], Saw=0.9, Pulse=0.2)
D('Strings', B, 'Orchestra Swell', 'huge, rising', 'A wide string bed that rises slowly under a scene, in the spirit of cinematic synth music.', Attack=0.78, Release=0.8, Cutoff=0.5, Chorus=CH['both'], PW_Mode=1.0, PWM=0.55, LFO_Rate=0.15, Sustain=1.0)
D('Sub Bass', B, 'Ominous Floor', 'vast, threatening', 'A low drone that fills the room for tension cues, in the spirit of dark film scores.', Range=0.0, Sub=1.0, Saw=0.4, Noise=0.08, Attack=0.7, Release=0.9, Cutoff=0.22, Resonance=0.3, Chorus=CH['one'], Sustain=1.0)
D('Warm Pad', B, 'Distant Voices', 'open, sacred', 'An open choir-like pad heard from far away, in the spirit of cinematic synth music.', Pulse=0.9, Saw=0.0, Noise=0.05, Attack=0.62, Release=0.8, Cutoff=0.4, Resonance=0.42, Chorus=CH['two'], PWM=0.3)
D('E-Piano', B, 'Music Box Tower', 'delicate, eerie', 'A small music-box-like tone for quiet suspense scores, in the spirit of cinematic ambience.', Range=1.0, Pulse=0.45, Saw=0.0, Cutoff=0.72, Decay=0.5, Sustain=0.0, Release=0.55, Resonance=0.08, HPF=CH['two'], Chorus=CH['one'], LFO_Pitch=0.06, LFO_Rate=0.2)
D('Sweep', B, 'Tension Riser', 'tense, building', 'A long riser that builds into a hit, in the spirit of modern cinematic trailers.', Attack=0.88, Env_Amount=1.0, Cutoff=0.1, Resonance=0.55, Noise=0.35, Sustain=0.8, Release=0.2, Saw=1.0, Pulse=0.0)
D('E-Piano', B, 'Hopeful Keys', 'bright, open', 'A soft open keyboard for a hopeful theme, in the spirit of cinematic synth scores.', Pulse=0.6, Cutoff=0.55, Decay=0.58, Sustain=0.1, Release=0.5, Chorus=CH['two'], Sub=0.15, Range=0.5)
D('Wind', B, 'Desert Wind', 'dry, rushing', 'A dry wind for open landscapes, in the spirit of cinematic sound design.', Noise=0.9, Cutoff=0.55, Resonance=0.45, LFO_Filter=0.25, LFO_Rate=0.1, Attack=0.55, Release=0.7, HPF=CH['both'], Chorus=CH['off'])
D('Pluck', B, 'Sunken Bell', 'deep, drowned', 'A deep bell-like tone that rings long, in the spirit of dark cinematic scores.', Range=0.0, Pulse=0.5, Saw=0.0, Sub=0.3, Cutoff=0.32, Resonance=0.3, Decay=0.7, Sustain=0.0, Release=0.8, Env_Amount=0.4, Chorus=CH['two'])
D('Brass', B, 'Slow Brass Pad', 'warm, grand', 'A brass-flavoured pad that rises slowly, in the spirit of cinematic synth scores.', Attack=0.6, Release=0.65, Sustain=1.0, Cutoff=0.36, Env_Amount=0.45, Chorus=CH['both'], Saw=0.9, Pulse=0.7, Sub=0.2)
D('Warm Pad', B, 'Snow Light', 'still, pale', 'A still pale pad for a quiet ending, in the spirit of cinematic ambient scores.', Attack=0.7, Release=0.9, Cutoff=0.66, Saw=0.3, Pulse=0.3, Sub=0.0, Resonance=0.05, Chorus=CH['one'], HPF=CH['two'], Range=1.0)
D('Organ', B, 'Cathedral Pedal', 'solemn, wide', 'A solemn organ-like chord tone for sacred scenes, in the spirit of cinematic scores.', Range=0.0, Sub=0.8, Pulse=1.0, Cutoff=0.7, Release=0.4, Chorus=CH['both'], VCA=1.0, Attack=0.05)

# ---- House, Techno & Trance
B = 'House, Techno & Trance'
D('Pluck', B, 'Warehouse Stab', 'hard, club', 'A hard chord stab for warehouse house and techno, in the spirit of classic club music.', Saw=0.9, Pulse=0.5, Cutoff=0.34, Resonance=0.3, Env_Amount=0.7, Decay=0.26, Sustain=0.0, Release=0.16, Chorus=CH['two'], Range=0.5)
D('Fat Lead', B, 'Peak Hour Lead', 'huge, euphoric', 'A huge unison lead for the peak of a set, in the spirit of 90s trance.', Voices=1.0, Saw=1.0, Sub=0.2, Cutoff=0.66, Resonance=0.2, Chorus=CH['both'], Portamento=0.05, LFO_Pitch=0.05, Release=0.3)
D('E-Piano', B, 'Deep Chord House', 'soft, jazzy', 'A soft chord keyboard with chorus for deep house, in the spirit of late-80s Chicago and Detroit house.', Pulse=0.7, Sub=0.25, Cutoff=0.45, Decay=0.52, Sustain=0.2, Release=0.4, Chorus=CH['one'], HPF=CH['two'], LFO_Pitch=0.06, Key_Follow=0.7, Resonance=0.15)
D('Sub Bass', B, 'Rolling Sub', 'round, steady', 'A pure rolling sub for house and techno low ends, in the spirit of classic club music.', Sub=1.0, Saw=0.0, Pulse=0.3, Cutoff=0.2, Env_Amount=0.25, Decay=0.45, Sustain=0.8, Release=0.15, Resonance=0.05, Chorus=CH['off'], Range=0.0)
D('Wobble', B, 'Acid Rain', 'squelchy, wet', 'A squelchy resonant bass with a fast filter, in the spirit of late-80s acid house.', Saw=1.0, Sub=0.0, Cutoff=0.16, Resonance=0.85, Env_Amount=0.7, Decay=0.3, Sustain=0.1, LFO_Filter=0.0, Portamento=0.2, Voices=1.0, Release=0.12, Range=0.5)
D('Pluck', B, 'Trance Gate', 'fast, pumping', 'A short bright pluck for fast gated lines, in the spirit of 90s trance.', Saw=0.9, Pulse=0.3, Cutoff=0.42, Resonance=0.2, Env_Amount=0.55, Decay=0.2, Sustain=0.0, Release=0.1, Chorus=CH['both'], Range=0.5)
D('Sub Bass', B, 'Disco Walk', 'bouncy, warm', 'A bouncy warm bass for disco-house lines, in the spirit of late-70s Italo and disco.', Saw=0.5, Pulse=0.4, Sub=0.5, Cutoff=0.4, Env_Amount=0.5, Decay=0.34, Sustain=0.2, Release=0.18, Resonance=0.2, Chorus=CH['off'], Range=0.5)
D('Wobble', B, 'Robot Funk', 'funky, mechanical', 'A mono bass with fast filter movement and glide, in the spirit of French-house and electro-funk.', Voices=1.0, Portamento=0.3, LFO_Filter=0.4, LFO_Rate=0.75, Cutoff=0.4, Resonance=0.5, Sub=0.3, Saw=0.8)
D('Strings', B, 'Pumping Pad', 'pumping, wide', 'A wide pad with a fast, steady filter pulse, as if sidechained, in the spirit of French-house filter-disco.', LFO_Filter=0.55, LFO_Rate=0.72, Cutoff=0.5, Chorus=CH['both'], Attack=0.15, Release=0.4, Saw=0.9, Pulse=0.3)
D('Fat Lead', B, 'Sync Siren', 'urgent, piercing', 'A piercing lead with fast vibrato for sirens and breakdowns, in the spirit of rave and hardcore.', Range=1.0, Saw=1.0, Cutoff=0.8, Resonance=0.3, LFO_Pitch=0.35, LFO_Rate=0.85, LFO_Delay=0.0, Portamento=0.4, Voices=1.0, Chorus=CH['off'])
D('Organ', B, 'House Piano Stab', 'short, bright', 'A short percussive organ chord for the classic house stab, in the spirit of 90s house.', Cutoff=0.74, Pulse=0.9, Sub=0.2, Decay=0.22, Sustain=0.0, Release=0.12, VCA=0.0, Env_Amount=0.2, Chorus=CH['one'], Attack=0.0)
D('Sweep', B, 'Euphoria Rise', 'rising, bright', 'A bright rising sweep into the drop, in the spirit of festival trance.', Attack=0.7, Env_Amount=0.8, Cutoff=0.3, Resonance=0.45, Noise=0.2, Saw=0.9, Sustain=1.0, Release=0.15, Chorus=CH['both'])
D('Wind', B, 'Techno Rumble', 'low, rolling', 'A dark rolling rumble under a techno kick, in the spirit of warehouse techno.', Noise=0.9, Sub=0.6, Cutoff=0.18, Resonance=0.4, Decay=0.5, Sustain=0.6, Attack=0.02, Release=0.3, Range=0.0, Chorus=CH['off'], HPF=CH['off'])
D('Pluck', B, 'Open Hat Tick', 'short, hissing', 'A short noisy tick for offbeat accents, in the spirit of classic house and techno.', Noise=1.0, Saw=0.0, Pulse=0.0, Cutoff=0.9, Resonance=0.1, Decay=0.18, Sustain=0.0, Release=0.12, HPF=CH['both'], Env_Amount=0.2, Chorus=CH['off'])
D('Brass', B, 'Rave Stab', 'bright, hard', 'A bright hard brass chord for rave stabs, in the spirit of early-90s dance music.', Attack=0.0, Decay=0.3, Sustain=0.2, Release=0.18, Cutoff=0.5, Env_Amount=0.45, Chorus=CH['both'], Saw=1.0, Pulse=0.5, Range=1.0)
D('Sub Bass', B, 'Kick Bass', 'thumping, short', 'A short thumping low note that works as kick and bass, in the spirit of classic house.', Sub=1.0, Saw=0.0, Pulse=0.0, Cutoff=0.26, Env_Amount=0.5, Decay=0.28, Sustain=0.0, Release=0.1, Resonance=0.1, Range=0.0, Chorus=CH['off'])
D('Strings', B, 'Strobe Pad', 'flashing, bright', 'A bright pad with a fast pulse-width flutter, in the spirit of peak-time trance.', PW_Mode=1.0, PWM=0.65, LFO_Rate=0.8, Pulse=0.8, Saw=0.5, Cutoff=0.62, Attack=0.2, Release=0.4, Chorus=CH['both'])

# ---- IDM & Ambient
B = 'IDM & Ambient'
D('Wind', B, 'Dust Tape', 'grainy, warm', 'A grainy bed of filtered noise like worn tape, in the spirit of hazy Scottish electronica.', Noise=0.55, Pulse=0.3, Saw=0.2, Cutoff=0.38, Resonance=0.35, Attack=0.5, Release=0.7, LFO_Filter=0.3, LFO_Rate=0.35, Chorus=CH['one'])
D('E-Piano', B, 'Crushed Glass', 'brittle, small', 'A brittle small keyboard tone, in the spirit of 90s IDM.', Range=1.0, Pulse=0.4, Cutoff=0.6, Resonance=0.25, Decay=0.4, Sustain=0.0, Release=0.4, HPF=CH['two'], Chorus=CH['off'], LFO_Pitch=0.04, LFO_Rate=0.9)
D('E-Piano', B, 'Warped Box', 'wobbly, nostalgic', 'A music-box-like tone with a slow pitch wobble, in the spirit of nostalgic IDM.', Range=1.0, LFO_Pitch=0.3, LFO_Rate=0.2, LFO_Delay=0.0, Cutoff=0.65, Decay=0.55, Sustain=0.0, Release=0.6, Pulse=0.5, Sub=0.0, Chorus=CH['one'])
D('Warm Pad', B, 'Night Bus Pad', 'deep, wet', 'A deep pad with a slow dark filter, in the spirit of rainy late-night electronica.', Cutoff=0.28, LFO_Filter=0.3, LFO_Rate=0.15, Sub=0.5, Attack=0.55, Release=0.8, Resonance=0.3, Chorus=CH['two'], Range=0.0)
D('Wind', B, 'Rain On Tin', 'crackling, bright', 'Noise with fast random-like filter motion like rain on a roof, in the spirit of ambient and IDM textures.', Noise=0.8, Cutoff=0.6, Resonance=0.5, LFO_Filter=0.75, LFO_Rate=0.9, Attack=0.1, Release=0.3, HPF=CH['both'], Chorus=CH['off'])
D('Pluck', B, 'Folded Marimba', 'woody, odd', 'A wooden pluck with bent pitch, in the spirit of off-kilter IDM melodies.', Pulse=0.6, Saw=0.0, Cutoff=0.4, Resonance=0.4, Decay=0.34, Env_Amount=0.5, LFO_Pitch=0.2, LFO_Rate=0.78, LFO_Delay=0.0, Portamento=0.15, Chorus=CH['off'])
D('Pluck', B, 'Lopsided Pluck', 'skewed, quick', 'A very short bouncy pluck for broken rhythms, in the spirit of 90s IDM.', Saw=0.7, Cutoff=0.45, Resonance=0.3, Env_Amount=0.5, Decay=0.2, Sustain=0.0, Release=0.1, Range=0.5, Chorus=CH['one'], Pulse=0.8)
D('E-Piano', B, 'Tape Wobble Keys', 'warm, drunk', 'A soft electric piano on a wobbling tape, in the spirit of lo-fi ambient electronica.', LFO_Pitch=0.22, LFO_Rate=0.28, LFO_Delay=0.0, Chorus=CH['two'], Cutoff=0.42, Pulse=0.8, Sub=0.2, Decay=0.6, Sustain=0.22, HPF=CH['off'])
D('Strings', B, 'Fog Horn Pad', 'far, soft', 'A soft pad that fades into fog, in the spirit of ambient electronica.', Attack=0.65, Release=0.85, Cutoff=0.3, Saw=0.6, Pulse=0.2, Sub=0.3, Chorus=CH['one'], Resonance=0.1, Range=0.0)
D('Wind', B, 'Vinyl Haze', 'hissy, soft', 'A soft noise bed like the hiss of vinyl, in the spirit of lo-fi electronica.', Noise=0.45, Pulse=0.0, Saw=0.0, Cutoff=0.46, Resonance=0.15, Attack=0.35, Release=0.5, HPF=CH['two'], Chorus=CH['two'], Sustain=0.8)
D('Warm Pad', B, 'Sleep Chord', 'soft, drowsy', 'A soft drowsy chord pad that never rushes, in the spirit of ambient music for sleep.', Attack=0.72, Release=0.85, Cutoff=0.32, Saw=0.5, Pulse=0.4, Resonance=0.0, Chorus=CH['one'], LFO_Rate=0.06, LFO_Filter=0.2)
D('Pluck', B, 'Drift Bell', 'metallic, slow', 'A slow metallic bell-like tone that bends gently, in the spirit of ambient and IDM.', Range=1.0, Pulse=0.5, Saw=0.0, Sub=0.2, Cutoff=0.5, Resonance=0.35, Decay=0.7, Sustain=0.0, Release=0.75, Env_Amount=0.3, LFO_Pitch=0.1, LFO_Rate=0.3, Chorus=CH['two'])
D('Sub Bass', B, 'Rainy Sub', 'dark, soft', 'A dark soft sub bass with a long tail, in the spirit of late-night UK bass music.', Sub=0.95, Saw=0.0, Pulse=0.2, Cutoff=0.22, Env_Amount=0.2, Decay=0.6, Sustain=0.5, Release=0.5, Resonance=0.08, Chorus=CH['one'], Range=0.0)
D('Warm Pad', B, 'Detuned Memory', 'blurred, old', 'A pad with an unsteady pitch like a half-remembered tune, in the spirit of hazy electronica.', LFO_Pitch=0.18, LFO_Rate=0.2, LFO_Delay=0.0, Attack=0.5, Release=0.65, Chorus=CH['both'], Cutoff=0.45, Saw=0.7, Pulse=0.3, Sub=0.0)
D('Pluck', B, 'Kalimba Haze', 'soft, plucky', 'A soft thumb-piano-like pluck with a hazy tail, in the spirit of gentle electronica.', Pulse=0.5, Saw=0.0, Sub=0.0, Range=1.0, Cutoff=0.52, Resonance=0.05, Decay=0.5, Sustain=0.0, Release=0.55, Env_Amount=0.35, Chorus=CH['two'])
D('Strings', B, 'Grain Choir', 'hazy, wide', 'A hazy wide pad of detuned strings with a slow flutter, in the spirit of ambient electronica.', Attack=0.6, Release=0.75, Cutoff=0.36, LFO_Pitch=0.12, LFO_Rate=0.6, LFO_Delay=0.0, Chorus=CH['both'], Saw=0.8, Pulse=0.4, Noise=0.08, HPF=CH['one'])

# ---- Industrial & Dark
B = 'Industrial & Dark'
D('Wobble', B, 'Gutter Bass', 'filthy, heavy', 'A filthy resonant bass for heavy tracks, in the spirit of 90s industrial rock.', Saw=1.0, Sub=0.7, Noise=0.1, Cutoff=0.22, Resonance=0.7, LFO_Filter=0.8, LFO_Rate=0.62, Range=0.0, Chorus=CH['off'], Env_Amount=0.0)
D('Wind', B, 'Concrete Drone', 'cold, huge', 'A cold concrete drone that sits under a mix, in the spirit of industrial and dark-ambient textures.', Noise=0.3, Sub=0.9, Saw=0.5, Range=0.0, Cutoff=0.2, Resonance=0.55, Attack=0.4, Release=0.7, Sustain=1.0, Chorus=CH['off'], LFO_Filter=0.2, LFO_Rate=0.12)
D('Fat Lead', B, 'Rust Saw', 'rasping, hard', 'A rasping hard lead, in the spirit of industrial-rock synth lines.', Saw=1.0, Pulse=0.6, Sub=0.5, Cutoff=0.6, Resonance=0.55, Chorus=CH['off'], Voices=1.0, Portamento=0.1, LFO_Pitch=0.2, LFO_Rate=0.8, LFO_Delay=0.0)
D('Sub Bass', B, 'Crushed Kick', 'hard, short', 'A short hard low thud with a sharp edge, in the spirit of industrial dance music.', Sub=1.0, Saw=0.2, Cutoff=0.34, Env_Amount=0.8, Decay=0.22, Sustain=0.0, Release=0.08, Resonance=0.4, Range=0.0, Chorus=CH['off'], Noise=0.05)
D('Wind', B, 'Metal Snare', 'cracking, hard', 'A cracking noise burst with a hard edge, in the spirit of industrial drum machines.', Noise=1.0, Pulse=0.3, Cutoff=0.75, Resonance=0.3, Decay=0.24, Sustain=0.0, Release=0.15, Env_Amount=0.3, HPF=CH['both'], Attack=0.0, Chorus=CH['off'])
D('Strings', B, 'Cold War Pad', 'icy, tense', 'A cold tense pad with a thin edge, in the spirit of early-80s dark synth music.', Cutoff=0.34, Resonance=0.45, Saw=1.0, Pulse=0.0, HPF=CH['two'], Attack=0.5, Release=0.7, Chorus=CH['off'], LFO_Pitch=0.06, LFO_Rate=0.5, LFO_Delay=0.8)
D('Fat Lead', B, 'Alarm Drone', 'harsh, repeating', 'A harsh alarm tone with wide vibrato, in the spirit of dystopian electronic scores.', Range=1.0, Pulse=1.0, Saw=0.0, PWM=0.1, Cutoff=0.7, Resonance=0.3, LFO_Pitch=0.55, LFO_Rate=0.85, LFO_Delay=0.0, Chorus=CH['off'], Sustain=1.0, Voices=1.0)
D('Wind', B, 'Pressure Wave', 'huge, low', 'A low pressure wave of dark noise, in the spirit of industrial sound design.', Noise=0.85, Sub=0.8, Range=0.0, Cutoff=0.3, Resonance=0.3, Attack=0.45, Release=0.85, Decay=0.6, Sustain=0.5, Chorus=CH['off'], LFO_Filter=0.2, LFO_Rate=0.1)
D('E-Piano', B, 'Scrap Hit', 'clanging, hard', 'A hard clanging metal-like hit, in the spirit of industrial percussion.', Pulse=0.7, Saw=0.5, Noise=0.2, Cutoff=0.55, Resonance=0.5, Decay=0.3, Sustain=0.0, Release=0.2, Env_Amount=0.45, HPF=CH['both'], Chorus=CH['off'], Range=1.0, PWM=0.2)
D('Sub Bass', B, 'Mono Menace', 'raw, threatening', 'A raw mono bass that growls under the filter, in the spirit of dark synth-pop and industrial.', Voices=1.0, Saw=0.9, Pulse=0.3, Sub=0.6, Cutoff=0.26, Resonance=0.55, Env_Amount=0.45, Decay=0.4, Sustain=0.4, Portamento=0.12, Chorus=CH['off'], Range=0.0)
D('Wind', B, 'Cathode Hum', 'buzzing, slow', 'A buzzing tone that breathes slowly, in the spirit of dark ambient and industrial.', Noise=0.15, Pulse=0.8, Saw=0.5, Range=0.0, Cutoff=0.4, Resonance=0.45, LFO_Filter=0.45, LFO_Rate=0.2, Attack=0.35, Release=0.6, Sustain=1.0, Chorus=CH['off'], PWM=0.1)
D('Pluck', B, 'Siren Chatter', 'nervous, random', 'A nervous chattering pluck with fast filter motion, in the spirit of dark sci-fi scores.', Saw=0.6, Pulse=0.5, Cutoff=0.4, Resonance=0.6, LFO_Filter=0.7, LFO_Rate=0.95, Decay=0.3, Sustain=0.2, Release=0.2, Env_Amount=0.4, Chorus=CH['off'], Range=1.0)
D('Wobble', B, 'Night Shift', 'dark, driving', 'A dark pulsing bass with a hard edge, in the spirit of 80s dark-wave and EBM.', Saw=0.9, Sub=0.3, Cutoff=0.28, Resonance=0.6, LFO_Filter=0.5, LFO_Rate=0.7, Voices=1.0, Chorus=CH['off'], Sustain=0.7, Release=0.1)
D('E-Piano', B, 'Black Glass', 'cold, sharp', 'A cold sharp bell-like hook, in the spirit of 80s dark-wave.', Range=1.0, Pulse=0.5, Cutoff=0.55, Resonance=0.4, Decay=0.52, Sustain=0.0, Release=0.5, HPF=CH['two'], Chorus=CH['off'], Env_Amount=0.5, Sub=0.0)
D('Pluck', B, 'Piston Pulse', 'rattling, low', 'A low rattling pulse like pistons, in the spirit of industrial rhythm.', Range=0.0, Pulse=0.8, Saw=0.2, Sub=0.5, Cutoff=0.34, Resonance=0.35, Decay=0.22, Sustain=0.0, Release=0.1, Env_Amount=0.6, LFO_Filter=0.5, LFO_Rate=0.88, Chorus=CH['off'])
D('Sweep', B, 'Coil Whine', 'thin, falling', 'A thin whine that rises and falls away, in the spirit of dark sci-fi sound design.', Attack=0.4, Decay=0.7, Env_Amount=0.9, Resonance=0.65, Cutoff=0.12, Sustain=0.0, Release=0.7, Saw=0.2, Pulse=0.7, Range=1.0, Chorus=CH['off'], HPF=CH['two'])

doc['categories'] = cats
doc['presets'] = presets
names = [p['name'] for p in presets]
assert len(set(names)) == len(names), [n for n in names if names.count(n) > 1]
json.dump(doc, open(path, 'w'), indent=2)
from collections import Counter
print(len(presets) - ORIG, dict(Counter(p['category'] for p in presets[ORIG:])))
