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

Pages: SEQ, SOUND, PATTERN, KIT, LOCKS. R1 steps through them; L1 + R1 steps back.

Pad layers (the grid-mode key): STEPS (pads = steps 1-16 of the selected voice), PLAY (pads play voices, pressure = velocity, quantised record while REC runs), PATTERN (pads pick A1-B8).

- D-pad moves; the centre click toggles/presses; left/right nudges a value; L1 + up/down picks the step type (step, accent, ratchet 2/3/4, flam); L1 + left/right is the tempo; reset = L1 + select.
- SEQ: eight voice rows plus the accent lane, a voice window (1-8 / 9-16) and pages of 16 steps (patterns can be 16, 32, 48 or 64 steps long). Touch: tap toggles a step, dragging across a row paints.
- SOUND: voice choice, five dials (Tune, Decay, Tone, Attack/Snappy, Level) and Pan, Mute, Solo, Hit, Reset voice. Dragging on a dial sets its value.
- PATTERN: 16 patterns, copy, paste, clear (asks twice), length, and the song chain (add, delete, clear, on).
- KIT: the six kits, the global dials (Accent, Swing, Drift, Drive, Out filter, Comp), tap or step write, eight save slots (SD card or `PORTAMAX_SAVES_DIR`, folder `analog_drums`).
- LOCKS: the sixteen steps of the selected voice (pages of 16), with the chance of each drawn as a bar and an L when it has a lock. The tiles under them edit the selected step: TUNE, DECAY and LEVEL locks (a lock replaces the voice's dial for that one step; OFF until you touch it; L1 + SELECT or UNLOCK STEP takes it off) and CHANCE (0 to 100 percent, ALWAYS by default; 0 never fires and sends no gate). Locks and chance follow the step through a ratchet or flam, copy/paste of a pattern, clear, and the saved bank (old banks load with none).
- KIT has a RATE button: the sequencer's step rate against the shared clock (x1 = the sixteenth grid every app follows, x2, x1/2, x3/2 triplet sixteenths, x3/4, x3). Tempo, transport and swing stay the shared clock's; only how many steps a beat holds is the drum machine's own. The default is x1. (the Tempo app and the transport); swing is applied by the clock's own swing maths.

## Ports

Notes in (an instrument on the note bus). Drum map, GM compatible: 36 BD, 38 SD, 41 LT, 45 MT, 48 HT, 37 RS, 39 CP, 42 CH, 46 OH, 49 CY, 51 RD, 56 CB, 75 CL, 70 MA, 64 CG, 54 TB (neighbouring GM notes fold onto the nearest voice, e.g. 35 to BD, 40 to SD, 44 to CH).

Audio out: `Analog Drums` (the mix) and one output per voice (`Analog Drums: BD` ...).

Mod inputs: per voice Trig, Level, Tune, Decay (`Analog Drums: BD Trig` ...); global Accent (depth), Accent Gate (accents what fires while high), Run (gate starts and stops the shared clock); `Mixer: Analog Drums Level`.

Mod outputs: per voice Gate, Step Clock, Accent Step.

## Covered / not covered

Covered: all of the above, with tests for band energy, kit differences, every dial on every voice, accent, choke, sample-accurate and block-size independent timing, swing, ratchet and flam, song chain, queued pattern, record quantise, trig/level/tune/decay/accent inputs, gate outputs, non-finite audio, no allocation on the audio thread, save/load, hints, and a display render with real pointer sequences.

Not covered: no samples (the 707-style kit is an emulation of its digital character, not of its ROM sounds); no per-voice swing, no per-step locks for pan or the other dials (tune, decay and level only); the sequencer can only lay out one pattern at a time (no pattern-level mute scenes); the song chain is a flat list; no MIDI clock output of its own (use the Tempo app); there is no tempo of its own (a second BPM would need a second clock: the Tempo app and the transport stay the one source, the RATE button multiplies it); the panel is drawn on the generic cell surface that Studio also uses (`DawPanel`, kind 49): it already is a data-driven panel with the app's own layout, and a new `.slint` would need a new active kind in `slint_home_live.rs`, which the patch/UI agents were editing, with nothing visible gained. A copy of Analog Drums keeps its kit, master section, rate and the dials that differ from the kit (not its patterns) and its banks in `saves/analog_drums-N`.

## Update 2026-11-07: PANEL, ACID, fill (see docs/DRUMS_AUDIT.md)

Views are now SEQ, SOUND, PANEL, ACID, PATT, KIT, LOCKS. Patterns are named A1-D4. PANEL shows the kit's classic machine (808-style for Boom 8,
909-style for Punch 9, level + tune for the other four) as one knob grid. ACID is a bass-line synth (`bass.rs`) with a 16-step line per
pattern slot, the audio output `Analog Drums: Bass`, ModBus inputs Bass Cutoff / Reso / Env Mod / Decay / Tune / Level / Overdrive, the
gate output Bass Gate and a note-bus instrument + source "Analog Drums Bass". FILL (PATT and PANEL) rolls the last four steps of each loop.
Copy / paste carries locks, chance and the bass line. The bass is added after the drum master section.
