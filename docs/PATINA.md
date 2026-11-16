# PATINA: forty kinds of wear

Patina is an effect: it processes one chosen source (the `Input` row), like Sweep. It adds the sound of a recording medium or a machine to any sound, from a good tape machine to a recording that has been chewed, buried and played to death. Every character is a real signal chain built from shared blocks (filters, a saturator, a wow and flutter delay line, a bit and rate crusher, a compander, crackle, dropouts, a pitch shifter and a few more), not a recording of anything. Nothing here has been listened to on hardware yet; the numbers come from measurements in the unit tests.

This file is generated from the table in `src/apps/patina/wear.rs`; the numbers below are the mild end (AGE 0%) and the ruined end (AGE 100%) of every character.

## Controls

| Setting | What it does |
|---|---|
| Wear | The character, 1 to 40. Pads pick it: bottom-left is the first of the page, rising to the right and then upward. |
| Age | How worn it is: every number of the character slides from its mild to its ruined end. L1 + D-pad left/right moves it from anywhere. |
| Amount | Dry against wet. At 0% the sound is exactly the input. |
| Noise | The noise sources of the character (hiss, hum, crackle, tones). 0% removes them, 200% doubles them. |
| Wow | Speed error of the character (wow, flutter, drift). 0% removes it, 200% doubles it. |
| Morph to | The second character (L1 + a pad picks it). |
| Morph | Crossfade between the two characters. A hand over the right depth sensor pushes it toward the second. |
| Page | Which sixteen characters the pads pick. |
| Level | Output level. |

A hand over the left depth sensor ages the sound. With nothing patched (or no sound for two seconds) it is silent: the noise only lives while the input does.

Jacks: `Patina: Amount`, `Patina: Age`, and `Mixer: Patina Level`.

## Bank 1: CLEAN-ISH

From a clean machine to a worn tape: small amounts of saturation, hiss and speed error.

### 1. STUDIO

A good tape machine at full tilt: a little saturation, a slight head bump, a trace of hiss.

AGE 0% to 100%:

- hiss level (dB): -84 to -66
- saturation: 0.15 to 0.5
- head bump (dB): 1 to 2.5
- bump frequency (Hz): 70
- wow depth: 0.0001 to 0.0006
- flutter depth: 0.0003
- high cut (Hz): 17000
- low cut (Hz): 25

### 2. REEL 15

A reel to reel at 15 inches a second: soft saturation, hiss, head bump, a gentle loss of treble.

AGE 0% to 100%:

- hiss level (dB): -76 to -58
- hiss colour: -0.1
- saturation: 0.35 to 0.9
- head bump (dB): 2 to 3.5
- bump frequency (Hz): 65
- wow depth: 0.0004 to 0.0014
- wow rate (Hz): 0.6
- flutter depth: 0.0003 to 0.0008
- high cut (Hz): 19000 to 14000
- low cut (Hz): 30

### 3. REEL 7

A reel to reel at 7.5 inches a second: more hiss, audible wow, treble rolled off, a fatter bump.

AGE 0% to 100%:

- hiss level (dB): -66 to -50
- hiss colour: -0.1
- saturation: 0.55 to 1.1
- head bump (dB): 3 to 4.5
- bump frequency (Hz): 90
- wow depth: 0.0012 to 0.003
- flutter depth: 0.0008 to 0.0018
- flutter rate (Hz): 7
- high cut (Hz): 13000 to 8500
- low cut (Hz): 35 to 45
- dropouts (per s): 0.1
- dropout depth: 0.4
- dropout length (ms): 20

### 4. CHROME

A good cassette on chrome tape: bright hiss, small wow and flutter, a faint dip in the top.

AGE 0% to 100%:

- hiss level (dB): -60 to -48
- hiss colour: -0.3 to -0.4
- saturation: 0.4 to 0.9
- wow depth: 0.0016 to 0.0035
- wow rate (Hz): 1.2
- flutter depth: 0.001 to 0.002
- flutter rate (Hz): 11
- high cut (Hz): 15000 to 11000
- low cut (Hz): 40 to 50
- treble dip (dB): -1.5 to -4
- dip frequency (Hz): 8000 to 7500
- dropouts (per s): 0.05
- dropout depth: 0.4
- dropout length (ms): 15

### 5. CASSETTE

An everyday cassette: loud hiss, wow and flutter, an azimuth-style dip in the treble, now and then a dropout.

AGE 0% to 100%:

- hiss level (dB): -52 to -42
- hiss colour: -0.4
- saturation: 0.7 to 1.3
- wow depth: 0.003 to 0.006
- wow rate (Hz): 1.1
- flutter depth: 0.0016 to 0.003
- flutter rate (Hz): 10
- high cut (Hz): 11000 to 7500
- low cut (Hz): 50 to 80
- treble dip (dB): -3 to -7
- dip frequency (Hz): 7000 to 6000
- dropouts (per s): 0.15 to 0.6
- dropout depth: 0.5 to 0.7
- dropout length (ms): 15 to 20

### 6. VINYL

A record: crackle and pops, surface hiss, rumble from the turntable, a slow wobble once a turn.

AGE 0% to 100%:

- hiss level (dB): -64 to -48
- hiss colour: 0.2
- crackle (per s): 6 to 70
- pops (per s): 0.5 to 3
- click level (dB): -28 to -20
- rumble (dB): -54 to -40
- wow depth: 0.0008 to 0.003
- wow rate (Hz): 0.555
- saturation: 0.2 to 0.6
- high cut (Hz): 17000 to 10000
- low cut (Hz): 30 to 40

### 7. RADIO

A broadcast signal: a band-limited voice and music squeezed by a compressor, a little static.

AGE 0% to 100%:

- low cut (Hz): 150 to 300
- high cut (Hz): 7500 to 3800
- compander: 0.35 to 0.9
- saturation: 0.3 to 0.9
- hiss level (dB): -64 to -44
- hiss colour: 0.4
- crackle (per s): 4
- click level (dB): -26

### 8. CAR

A car stereo: a loudness curve with big bass and bright top, a compressor, road rumble and a tired speaker.

AGE 0% to 100%:

- head bump (dB): 4 to 8
- bump frequency (Hz): 70
- air shelf (dB): 2 to 5
- compander: 0.3 to 0.7
- rumble (dB): -52 to -34
- hiss level (dB): -72 to -50
- hiss colour: 1
- saturation: 0.3 to 1
- high cut (Hz): 16000 to 9000
- low cut (Hz): 50
- speaker low cut (Hz): 90
- speaker high cut (Hz): 9000

## Bank 2: LO-FI

Band-limited, crushed and noisy sources: cheap recorders, radios, phones.

### 9. WORN

A cassette played a thousand times: dull, wobbly, hissy, with frequent dropouts.

AGE 0% to 100%:

- hiss level (dB): -46 to -34
- hiss colour: -0.3
- wow depth: 0.007 to 0.016
- wow rate (Hz): 0.9
- flutter depth: 0.004 to 0.008
- flutter rate (Hz): 10
- high cut (Hz): 7000 to 3800
- low cut (Hz): 100 to 180
- treble dip (dB): -6 to -10
- dip frequency (Hz): 5500 to 4500
- dropouts (per s): 0.6 to 2.5
- dropout depth: 0.6 to 0.9
- dropout length (ms): 25 to 35
- saturation: 1 to 1.8
- drift: 0.004

### 10. 8-BIT

An early sampler: bit reduction and a held sample rate with no anti-alias filter, so it aliases.

AGE 0% to 100%:

- bit depth: 9 to 3.5
- sample rate (Hz): 24000 to 4500
- speaker high cut (Hz): 12000 to 4000
- hiss level (dB): -84 to -66

### 11. PHONE

A telephone line: a 300 to 3400 Hz band, clipping, crackle, hum, and at the end a digital grit.

AGE 0% to 100%:

- low cut (Hz): 300 to 450
- high cut (Hz): 3400 to 2600
- saturation: 1.3 to 3
- crackle (per s): 1 to 14
- click level (dB): -34 to -22
- hiss level (dB): -64 to -44
- mains hum (dB): -70 to -48
- compander: 0.3 to 0.5
- dropouts (per s): 0.3
- dropout depth: 0.8
- dropout length (ms): 40
- bit depth: 10
- sample rate (Hz): 8000

### 12. AM RADIO

An AM set: a narrow band, a heterodyne whine from a neighbouring station, static and fading.

AGE 0% to 100%:

- low cut (Hz): 120 to 250
- high cut (Hz): 5000 to 3000
- hiss level (dB): -62 to -42
- hiss colour: 0.6 to 0.7
- stray tone (dB): -54 to -34
- tone frequency (Hz): 3200 to 4200
- tone wander: 0.02 to 0.12
- compander: 0.4 to 0.8
- crackle (per s): 1 to 10
- click level (dB): -30 to -24
- fade: 0.1 to 0.5
- saturation: 0.8

### 13. SHORTWAVE

A distant station: a drifting carrier, deep fading, atmospherics, a sweeping low-pass.

AGE 0% to 100%:

- low cut (Hz): 200 to 300
- high cut (Hz): 4500 to 3000
- hiss level (dB): -56 to -38
- hiss colour: 0.5
- stray tone (dB): -50 to -30
- tone frequency (Hz): 1200
- tone wander: 0.3 to 0.9
- fade: 0.35 to 0.85
- drift: 0.002 to 0.01
- crackle (per s): 3 to 25
- pops (per s): 0.3 to 2
- click level (dB): -26 to -20
- filter wobble (octaves): 0.6
- wobble rate (Hz): 0.2
- compander: 0.5

### 14. ANSWERING

An answering machine's micro cassette: narrow, wobbly, hum from the motor, now and then a dropout.

AGE 0% to 100%:

- low cut (Hz): 250 to 400
- high cut (Hz): 4200 to 2600
- hiss level (dB): -50 to -36
- hiss colour: -0.2
- wow depth: 0.008 to 0.02
- wow rate (Hz): 1.1
- flutter depth: 0.005 to 0.012
- saturation: 1 to 1.8
- compander: 0.3 to 0.5
- dropouts (per s): 0.2 to 1.5
- dropout depth: 0.7 to 0.9
- dropout length (ms): 25 to 35
- mains hum (dB): -64 to -46
- bit depth: 11
- sample rate (Hz): 11025

### 15. TIN

A speaker in a biscuit tin: a short feedback comb for the cavity, a thin small-speaker band.

AGE 0% to 100%:

- speaker low cut (Hz): 200 to 350
- speaker high cut (Hz): 6500 to 3500
- comb time (ms): 0.9 to 1.4
- comb feedback: 0.5 to 0.82
- comb mix: 0.5 to 0.85
- saturation: 0.6 to 1.5
- hiss level (dB): -62

### 16. OLD TV

The speaker of an old television: a small-cone band, mains buzz, a compressed boxy sound.

AGE 0% to 100%:

- speaker low cut (Hz): 140 to 260
- speaker high cut (Hz): 7500 to 4200
- mains hum (dB): -56 to -30
- saturation: 0.5 to 1.6
- compander: 0.2 to 0.5
- hiss level (dB): -76 to -56
- hiss colour: 0.3
- crackle (per s): 3
- click level (dB): -28
- head bump (dB): 5
- bump frequency (Hz): 400

## Bank 3: VIDEO + TOY

Video, toys and handhelds: head noise, tiny speakers, stray tones.

### 17. VIDEO

A video tape's audio track: pitch wobbling with the picture, a head-switch tick, a few dropouts.

AGE 0% to 100%:

- wow depth: 0.002 to 0.006
- wow rate (Hz): 1.3
- flutter depth: 0.003 to 0.01
- flutter rate (Hz): 15
- drift: 0.003 to 0.01
- hiss level (dB): -58 to -44
- hiss colour: 0.2
- head-switch bursts (per s): 50
- burst level (dB): -54 to -38
- high cut (Hz): 13000 to 7500
- low cut (Hz): 40 to 60
- saturation: 0.4 to 0.9
- dropouts (per s): 0.1 to 1.2
- dropout depth: 0.5 to 0.8
- dropout length (ms): 8 to 12

### 18. WORN VIDEO

A video tape copied too many times: loose pitch, loud head-switch noise, long dropouts.

AGE 0% to 100%:

- wow depth: 0.008 to 0.02
- wow rate (Hz): 1
- flutter depth: 0.008 to 0.02
- flutter rate (Hz): 15
- drift: 0.008 to 0.02
- hiss level (dB): -46 to -34
- head-switch bursts (per s): 50
- burst level (dB): -40 to -28
- dropouts (per s): 1 to 4
- dropout depth: 0.8 to 0.95
- dropout length (ms): 15 to 25
- high cut (Hz): 8000 to 4500
- low cut (Hz): 80 to 120
- saturation: 1 to 1.8

### 19. TOY KEYS

A toy keyboard: a tiny speaker, four-bit sound at a low rate with its aliasing.

AGE 0% to 100%:

- speaker low cut (Hz): 350 to 600
- speaker high cut (Hz): 7000 to 3500
- bit depth: 6 to 4
- sample rate (Hz): 16000 to 7000
- saturation: 0.8 to 2
- hiss level (dB): -76 to -60

### 20. TALKER

A talking toy: the playback speed wanders and the sample rate wobbles with it.

AGE 0% to 100%:

- bit depth: 8 to 5
- sample rate (Hz): 12000 to 7000
- sample-rate wobble: 0.1 to 0.5
- wow depth: 0.01 to 0.04
- wow rate (Hz): 2 to 3.5
- speaker high cut (Hz): 4500 to 3000
- speaker low cut (Hz): 300 to 500
- saturation: 1 to 2
- hiss level (dB): -64 to -50
- flutter depth: 0.02

### 21. MUSIC BOX

A music box: resonant metal bars ring along with the sound, a cranked, slightly uneven speed.

AGE 0% to 100%:

- resonant chimes: 0.5 to 1.6
- low cut (Hz): 300 to 700
- high cut (Hz): 9000 to 6000
- wow depth: 0.002 to 0.008
- wow rate (Hz): 0.5
- saturation: 0.3
- flutter depth: 0.004
- flutter rate (Hz): 6
- hiss level (dB): -60
- comb time (ms): 0.5
- comb feedback: 0.3
- comb mix: 0.2

### 22. HANDHELD

A handheld game console: one-bit pulse noise that rides the sound, a low bit depth and rate.

AGE 0% to 100%:

- pulse noise (dB): -46 to -28
- pulse noise rate (Hz): 4000 to 7000
- bit depth: 8 to 4
- sample rate (Hz): 22000 to 8000
- speaker high cut (Hz): 9000 to 4000
- speaker low cut (Hz): 200 to 400
- saturation: 0.6 to 1.4

### 23. DYING

A toy with a dying battery: pitch and level sink over fourteen seconds, then it is swapped and starts again.

AGE 0% to 100%:

- dying battery: 0.5 to 1
- hiss level (dB): -70 to -50
- saturation: 0.5 to 1.5
- speaker low cut (Hz): 200 to 300
- speaker high cut (Hz): 8000 to 3500
- bit depth: 7
- sample rate (Hz): 12000

### 24. WALKIE

A cheap walkie-talkie: a narrow voice band, compander pumping, a squelch tail when the signal stops.

AGE 0% to 100%:

- low cut (Hz): 300 to 400
- high cut (Hz): 3200 to 2600
- compander: 0.5 to 1
- noise tail (dB): -34 to -22
- hiss level (dB): -60 to -40
- hiss colour: 0.5
- saturation: 1 to 2
- pumping: 1
- crackle (per s): 6
- click level (dB): -26
- dropouts (per s): 0.5
- dropout depth: 0.9
- dropout length (ms): 30
- bit depth: 9
- sample rate (Hz): 9000

## Bank 4: WEIRD

Strange: tape that is chewed, erased, underwater, haunted.

### 25. CHEW

A tape chewed by the machine: random slowdowns and pitch dives that catch up again.

AGE 0% to 100%:

- chew (per s): 0.15 to 1.2
- wow depth: 0.003 to 0.01
- wow rate (Hz): 1
- flutter depth: 0.002 to 0.006
- hiss level (dB): -56 to -44
- saturation: 0.6 to 1.2
- high cut (Hz): 12000 to 7500
- low cut (Hz): 50 to 80
- dropouts (per s): 0.5
- dropout depth: 0.6
- dropout length (ms): 20

### 26. EATEN

A tape eaten by the machine: the last tenth of a second loops and stutters until the tape frees itself.

AGE 0% to 100%:

- loops (per s): 0.12 to 1
- chew (per s): 0.05 to 0.3
- hiss level (dB): -60 to -46
- saturation: 0.5 to 1.3
- wow depth: 0.008
- high cut (Hz): 7000
- dropouts (per s): 0.5
- dropout depth: 0.7
- dropout length (ms): 20

### 27. ERASE

A tape passing a magnet: the treble drains away and slowly returns, over and over.

AGE 0% to 100%:

- erase: 0.35 to 1
- hiss level (dB): -62 to -46
- wow depth: 0.002 to 0.006
- saturation: 0.4 to 0.9

### 28. UNDERWATER

A tape at the bottom of a tank: a dark moving low-pass, a heavy slow wobble, a lowered pitch.

AGE 0% to 100%:

- high cut (Hz): 2800 to 600
- high cut resonance: 0.9 to 2.5
- filter wobble (octaves): 0.6 to 1.4
- wobble rate (Hz): 0.25 to 0.4
- wow depth: 0.005 to 0.02
- wow rate (Hz): 0.35 to 0.3
- pitch shift: -0.02 to -0.07
- hiss level (dB): -66 to -50
- hiss colour: 1
- saturation: 0.5

### 29. GHOST

Print-through: a quiet backwards copy of the sound and a faint echo behind it, like layers of tape bleeding.

AGE 0% to 100%:

- ghost: 0.25 to 0.9
- hiss level (dB): -66 to -52
- wow depth: 0.001 to 0.004
- high cut (Hz): 9000
- saturation: 0.5

### 30. MELT

A tape left in the sun: wow and flutter grow the longer it plays, up to a loose sway.

AGE 0% to 100%:

- melt: 2 to 10
- wow depth: 0.002 to 0.004
- wow rate (Hz): 0.7
- flutter depth: 0.001 to 0.003
- hiss level (dB): -62 to -48
- saturation: 0.5 to 1.1
- drift: 0.006
- high cut (Hz): 8000

### 31. BETWEEN

A radio between stations: noise swells, stray tones drift in and out, the voice fades.

AGE 0% to 100%:

- noise swell: 0.35 to 1
- stray tone (dB): -58 to -32
- tone frequency (Hz): 900 to 1800
- tone wander: 0.15 to 0.8
- hiss level (dB): -56 to -34
- hiss colour: 0.3 to 0.4
- fade: 0.25 to 0.8
- low cut (Hz): 120 to 200
- high cut (Hz): 7000 to 4500
- crackle (per s): 8
- click level (dB): -26
- compander: 0.6
- pumping: 1

### 32. HAUNTED

Something in the machine: resonant whistles sweep through the sound at random.

AGE 0% to 100%:

- whistles (per s): 0.15 to 0.9
- hiss level (dB): -64 to -52
- high cut (Hz): 10000 to 6000
- wow depth: 0.002 to 0.006
- low cut (Hz): 100
- drift: 0.004

## Bank 5: RUIN

Ruin: the recording is falling apart.

### 33. BROKEN

A torn speaker cone: a fast random clip, a buzzing rattle, a thin box of a sound.

AGE 0% to 100%:

- rattle: 0.3 to 1
- speaker low cut (Hz): 200 to 500
- speaker high cut (Hz): 9000 to 4500
- saturation: 0.8 to 2.5
- crackle (per s): 10
- click level (dB): -22

### 34. DUST

Dust in the gears: grains of crackle whose density follows how loud the sound is.

AGE 0% to 100%:

- dust: 0.25 to 1
- hiss level (dB): -70 to -56
- crackle (per s): 20
- click level (dB): -26

### 35. BLOWN

Tape pushed far past its limit: heavy saturation, flattened and fuzzy.

AGE 0% to 100%:

- saturation: 3 to 12
- head bump (dB): 3 to 4
- hiss level (dB): -64 to -48
- low cut (Hz): 60 to 120
- high cut (Hz): 9000 to 5500
- crackle (per s): 4

### 36. SHRED

A shredded recording: a wandering sample rate, small bit depth, slowdowns and loops.

AGE 0% to 100%:

- bit depth: 10 to 5
- sample rate (Hz): 16000 to 5000
- sample-rate wobble: 0.5 to 1.2
- chew (per s): 0.3 to 1.5
- loops (per s): 0.1 to 1.2
- wow depth: 0.01 to 0.03
- hiss level (dB): -56 to -42
- flutter depth: 0.02
- dropouts (per s): 2
- dropout depth: 0.9
- dropout length (ms): 25

### 37. BURIED

A recording dug up from the ground: dark, crushed, hissing, with long dropouts.

AGE 0% to 100%:

- high cut (Hz): 1800 to 480
- low cut (Hz): 120 to 250
- bit depth: 9 to 4
- sample rate (Hz): 12000 to 5000
- hiss level (dB): -48 to -34
- saturation: 1.2 to 2.5
- filter wobble (octaves): 0.3 to 1
- wobble rate (Hz): 0.2
- dropouts (per s): 1
- dropout depth: 1
- dropout length (ms): 60

### 38. LOSS

A signal on its way out: long dropouts, swells of noise, a ticking head switch, a fading voice.

AGE 0% to 100%:

- dropouts (per s): 1.5 to 6
- dropout depth: 0.8 to 1
- dropout length (ms): 40 to 120
- hiss level (dB): -56 to -36
- fade: 0.3 to 1
- noise swell: 0.2 to 1
- head-switch bursts (per s): 7
- burst level (dB): -30
- bit depth: 8
- sample rate (Hz): 14000

### 39. WARBLE

A vibrato far past any machine: pitch swinging by several per cent, fast and slow at once.

AGE 0% to 100%:

- wow depth: 0.02 to 0.09
- wow rate (Hz): 3 to 4.5
- flutter depth: 0.01 to 0.06
- flutter rate (Hz): 6 to 11
- drift: 0.01 to 0.06
- hiss level (dB): -64 to -50

### 40. COLLAPSE

Everything at once: speed error, crush, dropouts, chew, loops, rattle, a dying pitch, whistles and noise.

AGE 0% to 100%:

- wow depth: 0.01 to 0.05
- flutter depth: 0.008 to 0.04
- hiss level (dB): -50 to -30
- saturation: 1.5 to 4
- bit depth: 10 to 3.5
- sample rate (Hz): 16000 to 4000
- dropouts (per s): 1 to 8
- dropout depth: 0.8 to 1
- chew (per s): 0.3 to 2
- crackle (per s): 10 to 80
- high cut (Hz): 8000 to 2200
- low cut (Hz): 80 to 200
- dying battery: 0.4 to 1
- melt: 6 to 10
- drift: 0.03
- dropout length (ms): 60
- loops (per s): 0.8
- pops (per s): 6
- rattle: 0.6
- noise swell: 0.8
- stray tone (dB): -30
- tone frequency (Hz): 700
- whistles (per s): 0.6
- speaker low cut (Hz): 150
- speaker high cut (Hz): 2800
- erase: 0.8
- mains hum (dB): -40
- dust: 0.5
