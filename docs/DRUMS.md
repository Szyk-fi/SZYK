# Analog Drums

A drum machine app (`src/apps/analog_drums/`, id `analog_drums`, category instrument, no Home tile). Six kits, sixteen voices each, a 16-pattern step sequencer and a patch of per-voice jacks. Every sound is synthesised in the audio callback; there are no samples.

Names: the UI and manifest use only neutral names. In this document only, the kits are described by the machine they follow ("808-style" and so on).

## Kits

| UI name | Modelled on | Character |
|---|---|---|
| Rhythm 78 | late-70s all-analog rhythm box | soft pinged-resonator kick and bongos, filtered-noise snare, ringing metal, guiro, claves, maracas, tambourine |
| Compact 6 | small analog box | gritty driven kick, triangle toms, thin high-passed metal hats |
| Digital 7 | 707-style (sample based originally) | the same kind of voices, synthesised, then given the digital stage: quantisation and a held sample rate |
| Boom 8 | 808-style | bridged-T kick/toms/conga/clave, two-tone snare plus noise, six detuned squares for hats and cymbal, two squares near 540 and 800 Hz for the cowbell |
| Punch 9 | 909-style | swept sine kick with a click and hard drive, two-oscillator snare with a long noise tail, a different metal bank, bright long hats |
| Rhythm 8K | CR-8000-style | the first box's circuits, tightened and brightened (own bongos, rim, clap, guiro, conga, maracas, tambourine) |

Voices (ports): BD SD LT MT HT RS CP CH OH CY RD CB CL MA CG TB. On the two rhythm boxes LT/MT/HT are bongos (BL BH BM) and RD is a guiro (GU). A voice the original machine never had is built in that machine's style and marked `*` on the Sound page.

Frequencies and times are chosen by ear and by the circuits' known behaviour; they are not measured from schematics.

## Synthesis notes

- `Ring`: a pinged complex-phasor resonator, i.e. a bridged-T. A short pulse excites it; a fast pitch sweep gives the click.
- `Tone`: sine, triangle, or polyBLEP square with an exponential frequency sweep.
- `Metal`: six detuned polyBLEP squares through filters (hats, cymbals, ride, tambourine).
- `Noise` layers: band, high or low pass state-variable filter, bursts (clap: 3-4 bursts then a tail), scrape (guiro).
- Every layer has an RC-style exponential envelope; the recipe ends in drive and a one-pole low-pass.
- Digital stage (Digital 7): bit reduction and sample hold.
- Accent: raises tone, snap and gain together (gain x 1 + 0.9 x amount).
- Choke: a closed hat cuts the open hat with a short ramp.
- Analog feel: DRIFT detunes each strike by up to 14 cents from a slow random walk (0 = exact), DRIVE is a master saturator, COMP a master compressor, OUT FILTER a two-pole low-pass.

## Controls

Pages: SEQ, SOUND, PATTERN, KIT. R1 steps through them; L1 + R1 steps back.

Pad layers (the grid-mode key): STEPS (pads = steps 1-16 of the selected voice), PLAY (pads play voices, pressure = velocity, quantised record while REC runs), PATTERN (pads pick A1-B8).

- D-pad moves; the centre click toggles/presses; left/right nudges a value; L1 + up/down picks the step type (step, accent, ratchet 2/3/4, flam); L1 + left/right is the tempo; reset = L1 + select.
- SEQ: eight voice rows plus the accent lane, a voice window (1-8 / 9-16) and pages of 16 steps (patterns can be 16, 32, 48 or 64 steps long). Touch: tap toggles a step, dragging across a row paints.
- SOUND: voice choice, five dials (Tune, Decay, Tone, Attack/Snappy, Level) and Pan, Mute, Solo, Hit, Reset voice. Dragging on a dial sets its value.
- PATTERN: 16 patterns, copy, paste, clear (asks twice), length, and the song chain (add, delete, clear, on).
- KIT: the six kits, the global dials (Accent, Swing, Drift, Drive, Out filter, Comp), tap or step write, eight save slots (SD card or `PORTAMAX_SAVES_DIR`, folder `analog_drums`).
- Tempo and run state are the shared clock's (the Tempo app and the transport); swing is applied by the clock's own swing maths.

## Ports

Notes in (an instrument on the note bus). Drum map, GM compatible: 36 BD, 38 SD, 41 LT, 45 MT, 48 HT, 37 RS, 39 CP, 42 CH, 46 OH, 49 CY, 51 RD, 56 CB, 75 CL, 70 MA, 64 CG, 54 TB (neighbouring GM notes fold onto the nearest voice, e.g. 35 to BD, 40 to SD, 44 to CH).

Audio out: `Analog Drums` (the mix) and one output per voice (`Analog Drums: BD` ...).

Mod inputs: per voice Trig, Level, Tune, Decay (`Analog Drums: BD Trig` ...); global Accent (depth), Accent Gate (accents what fires while high), Run (gate starts and stops the shared clock); `Mixer: Analog Drums Level`.

Mod outputs: per voice Gate, Step Clock, Accent Step.

## Covered / not covered

Covered: all of the above, with tests for band energy, kit differences, every dial on every voice, accent, choke, sample-accurate and block-size independent timing, swing, ratchet and flam, song chain, queued pattern, record quantise, trig/level/tune/decay/accent inputs, gate outputs, non-finite audio, no allocation on the audio thread, save/load, hints, and a display render with real pointer sequences.

Not covered: no samples (the 707-style kit is an emulation of its digital character, not of its ROM sounds); no per-step probability, per-step parameter locks, or per-voice swing; the sequencer can only lay out one pattern at a time (no pattern-level mute scenes); the song chain is a flat list; no MIDI clock output of its own (use the Tempo app); the Tempo/Run inputs: Run is supported, tempo comes from the shared clock only; the panel reuses the generic DAW surface (no dedicated `drum_*.slint`).
